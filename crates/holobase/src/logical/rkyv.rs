use super::*;
use std::panic::{AssertUnwindSafe, catch_unwind};

/// The error of rkyv's checks. It has no values, because damaged data panics.
#[derive(Debug, thiserror::Error)]
pub enum Damaged {}

impl Damaged {
    #[cold]
    pub fn panic(reason: impl core::fmt::Display) -> ! {
        panic!("stored data is damaged: {reason}")
    }
}

impl ::rkyv::rancor::Source for Damaged {
    fn new<E: core::fmt::Display>(error: E) -> Self {
        Self::panic(error)
    }
}

impl ::rkyv::rancor::Trace for Damaged {
    fn trace<R>(self, _: R) -> Self {
        self
    }
}

/// Encodes a struct or an enum. rkyv panics if it is too large, which is returned as an
/// error here.
pub fn to_bytes<T: RkyvAdmitted>(value: &T) -> Result<::rkyv::util::AlignedVec, CodecErr> {
    catch_unwind(AssertUnwindSafe(|| {
        ::rkyv::to_bytes::<::rkyv::rancor::Panic>(value)
    }))
    .ok()
    .map(|Ok(bytes)| bytes)
    // rkyv does not notice that several long texts are too large together.
    .filter(|bytes| bytes.len() <= i32::MAX as usize)
    .ok_or(CodecErr)
}

/// Compares one field. The build fails if it is not at `POSITION` in the declaration.
#[inline(always)]
pub fn cmp_field_at<Owner, Name, const POSITION: usize>(
    left: &::rkyv::Archived<Owner>,
    right: &::rkyv::Archived<Owner>,
) -> core::cmp::Ordering
where
    Owner: FieldsSchema + FieldSchema<Name>,
    Name: tstr::IsTStr + ?Sized,
    FieldValue<Owner, Name>: Orderable,
{
    const {
        FieldDesc::assert_at::<Owner, Name, POSITION>();
    }

    <FieldValue<Owner, Name> as Orderable>::cmp_archived(
        <Owner as FieldSchema<Name>>::project_archived(left),
        <Owner as FieldSchema<Name>>::project_archived(right),
    )
}

/// Like [`cmp_field_at`], inside keys that nothing has checked yet.
#[inline(always)]
pub fn cmp_key_field_at<Owner, Name, const POSITION: usize>(
    left: &StoredPart<'_, ::rkyv::Archived<Owner>>,
    right: &StoredPart<'_, ::rkyv::Archived<Owner>>,
) -> core::cmp::Ordering
where
    Owner: FieldsSchema + FieldSchema<Name>,
    Name: tstr::IsTStr + ?Sized,
    FieldValue<Owner, Name>: Orderable,
{
    const {
        FieldDesc::assert_at::<Owner, Name, POSITION>();
    }

    let offset = <Owner as FieldSchema<Name>>::ARCHIVED_OFFSET;
    <FieldValue<Owner, Name> as Orderable>::cmp_key_part(&left.part(offset), &right.part(offset))
}

/// Where stored bytes should hold an archived `T`. Nothing there is checked yet.
pub struct StoredPart<'stored, T> {
    stored: &'stored [u8],
    at: usize,
    archived: PhantomData<T>,
}

impl<'stored, T> StoredPart<'stored, T> {
    /// rkyv writes the root last, so it ends where the bytes end.
    pub fn root(stored: &'stored [u8]) -> Self {
        let at = stored
            .len()
            .checked_sub(::core::mem::size_of::<T>())
            .unwrap_or_else(|| Damaged::panic("a value is shorter than its type"));

        Self {
            stored,
            at,
            archived: PhantomData,
        }
    }

    /// Steps to what lies `offset` bytes into this part.
    pub fn part<U>(&self, offset: usize) -> StoredPart<'stored, U> {
        StoredPart {
            stored: self.stored,
            at: self.at + offset,
            archived: PhantomData,
        }
    }

    /// The bytes of this part itself, without what it points to.
    pub fn bytes(&self) -> &'stored [u8] {
        &self.stored[self.at..][..::core::mem::size_of::<T>()]
    }

    /// Reads this part after checking all of it.
    pub fn check(&self) -> &'stored T
    where
        T: ::rkyv::Portable
            + for<'a> ::rkyv::bytecheck::CheckBytes<::rkyv::api::high::HighValidator<'a, Damaged>>,
    {
        let Ok(part) = ::rkyv::api::high::access_pos::<T, Damaged>(self.stored, self.at);

        part
    }
}

impl<'stored> StoredPart<'stored, ::rkyv::string::ArchivedString> {
    /// Returns the bytes of a text, which sort like the text itself, after checking
    /// that they lie inside the stored value.
    #[inline(always)]
    pub fn text(&self) -> &'stored [u8] {
        let Ok(repr) = ::rkyv::api::low::access::<::rkyv::string::repr::ArchivedStringRepr, Damaged>(
            self.bytes(),
        );
        if repr.is_inline() {
            return repr.as_bytes();
        }

        // SAFETY: the text is not inline.
        let offset = unsafe { repr.out_of_line_offset() };
        let start = self.at.wrapping_add_signed(offset);
        start
            .checked_add(repr.len())
            .and_then(|end| self.stored.get(start..end))
            .unwrap_or_else(|| Damaged::panic("a text lies outside its value"))
    }
}

/// A type whose archived form can be read at any address, which is needed because redb
/// does not align the bytes that it returns.
///
/// [`assert_storable`] checks that `Archived<Self>` needs no alignment. That does not
/// cover what lies behind a pointer in it, such as the elements of an `ArchivedVec<T>`,
/// so every implementation names the types inside it in
/// [`STRUCTURE_CHECK`](Self::STRUCTURE_CHECK).
///
/// Nothing can verify that this list is complete. `#[holobase]` writes it from the
/// fields and variants.
#[doc(hidden)]
pub trait RkyvAdmitted:
    ::rkyv::Archive<
        Archived: for<'a> ::rkyv::bytecheck::CheckBytes<
            ::rkyv::api::high::HighValidator<'a, Damaged>,
        > + ::rkyv::Deserialize<Self, ::rkyv::api::high::HighDeserializer<Damaged>>
                      + Sized,
    > + for<'a> ::rkyv::Serialize<
        ::rkyv::api::high::HighSerializer<
            ::rkyv::util::AlignedVec,
            ::rkyv::ser::allocator::ArenaHandle<'a>,
            ::rkyv::rancor::Panic,
        >,
    > + Sized
{
    /// Calls `assert_storable::<Child>()` for every type inside this one, such as that
    /// of a field or an element. `()` claims that there is none.
    ///
    /// `Self` must not be in it, because `assert_storable::<Self>()` evaluates this
    /// constant.
    const STRUCTURE_CHECK: ();
}

/// Fails the build unless the archived forms of `T` and of every type inside it can be
/// read at any address.
#[doc(hidden)]
pub const fn assert_storable<T: Storable>() {
    const {
        let archived_align = ::core::mem::align_of::<::rkyv::Archived<T>>();

        ::const_panic::concat_assert!(
            archived_align == 1,
            "\ntype cannot implement `Storable` on the direct redb rkyv path",
            "\nrequired alignment: 1",
            "\narchived alignment: ",
            archived_align,
        );
        let () = <T as RkyvAdmitted>::STRUCTURE_CHECK;
    }
}

/// Fails the build unless an archived type is exactly as large as its declared fields.
/// Any other size means hidden fields or padding. For an enum, the sum is the tag and
/// the fields of its largest variant.
#[doc(hidden)]
pub const fn assert_archived_size_sum<T: Storable>(field_size_sum: usize) {
    let archived_size = ::core::mem::size_of::<::rkyv::Archived<T>>();
    ::const_panic::concat_assert!(
        archived_size == field_size_sum,
        "\narchived layout does not match its declared fields",
        "\narchived size: ",
        archived_size,
        "\nsum of archived field sizes: ",
        field_size_sum,
    );
}
