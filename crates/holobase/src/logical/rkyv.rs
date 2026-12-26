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

/// Encodes a record. rkyv panics if it is too large, which is an error here.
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

/// Compares one declared field after checking its position in the declaration.
///
/// The descriptor list is evaluated only by the compile-time assertion. The
/// runtime operation remains a statically dispatched archived projection and
/// value comparison.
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

/// Compares one declared field like [`cmp_field_at`], inside keys that nothing
/// has checked yet.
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
    /// Reads text as the bytes that order it, after checking that they lie
    /// inside the stored bytes.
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

/// Marks a type as complete and safe for the direct redb-backed rkyv path.
///
/// Most of what this trait stands for is proved rather than promised. The
/// supertraits are checked by the compiler, and [`assert_storable`] checks that
/// `Archived<Self>` has alignment one, so a wrong claim about `Self` fails the
/// build. Exactly one thing cannot be checked.
///
/// An impl promises that [`STRUCTURE_CHECK`](Self::STRUCTURE_CHECK) admits
/// **every** type reachable from `Archived<Self>`. Nothing can verify that: the
/// compiler cannot enumerate what an archived graph reaches, so completeness is
/// the impl author's claim and no assertion will catch its absence.
///
/// The root alignment check does not stand in for it. Alignment propagates
/// upward through *inline* members, so an over-aligned field would already fail
/// `assert_storable::<Self>()` on its own. It does not propagate through
/// *out-of-line* ones: `ArchivedVec<T>` is a relative pointer and a length,
/// alignment one whatever `T` is, while its elements sit elsewhere in the
/// buffer. A type that reaches an over-aligned archived type through a vector
/// therefore passes the root check, and only this trait's recursion into the
/// element type rejects it.
///
/// `#[holobase]` emits `STRUCTURE_CHECK` from the field and variant list, so
/// for a derived type the claim is made mechanically. A hand-written impl is
/// making it by hand.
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
    /// Admits the types reachable from this type's archived form.
    ///
    /// Derived types use this to check fields and variant payloads. Containers
    /// use it to check element types. Leaf types usually use `()`, which is a
    /// claim that nothing is reachable, not a way to opt out of checking.
    ///
    /// Every entry is one `assert_storable::<Child>()`, which checks that
    /// child's alignment and then recurses into its own admission, so admitting
    /// the root walks the whole graph. Omitting a child stops that walk.
    ///
    /// Do not check `Self` here; `assert_storable::<Self>()` does that.
    const STRUCTURE_CHECK: ();
}

/// Checks the archived placement proof required by [`Storable`].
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

/// Checks that a derived archived struct has the expected inline layout.
///
/// The controlled macro passes the sum of the archived field sizes. The check
/// assumes its generated align-one archived struct has no hidden fields or
/// padding and fails closed if rustc or rkyv changes that assumption. It is a
/// canary for inline layout, not proof of the out-of-line archived graph. For an
/// enum the sum is the tag and the fields of its largest variant.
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
