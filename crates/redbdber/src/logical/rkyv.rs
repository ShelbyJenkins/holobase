use super::*;

/// Compares one declared field after checking its persistent position and role.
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
        FieldDesc::<Owner>::assert_at::<Name, POSITION, true>();
        assert_ordered::<FieldValue<Owner, Name>>();
    }

    <FieldValue<Owner, Name> as Orderable>::cmp_archived(
        <Owner as FieldSchema<Name>>::project_archived(left),
        <Owner as FieldSchema<Name>>::project_archived(right),
    )
}

/// Marks a type as complete and safe for the direct redb-backed rkyv path.
///
/// Most of what this trait stands for is proved rather than promised. The
/// supertraits are checked by the compiler, and [`assert_storable`] checks that
/// `Archived<Self>` has alignment one, so a wrong claim about `Self` fails the
/// build. Exactly one thing cannot be checked, and it is the reason the trait
/// is `unsafe`.
///
/// # Safety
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
/// Skipping that recursion is undefined behavior rather than a wrong answer,
/// because [`Ordered::view_for_cmp`](super::order::Ordered::view_for_cmp) may
/// read an archived root without validating it. Validated access reports a
/// misaligned pointee as an error; unchecked access forms the reference and
/// hands it to a comparator.
///
/// `#[redbdber]` emits `STRUCTURE_CHECK` from the field and variant list, so
/// for a derived type the claim is made mechanically. A hand-written impl is
/// making it by hand.
#[doc(hidden)]
pub unsafe trait RkyvAdmitted:
    ::rkyv::Archive<
        Archived: for<'a> ::rkyv::bytecheck::CheckBytes<
            ::rkyv::api::high::HighValidator<'a, ::rkyv::rancor::Error>,
        > + ::rkyv::Deserialize<
            Self,
            ::rkyv::api::high::HighDeserializer<::rkyv::rancor::Error>,
        > + Sized,
    > + for<'a> ::rkyv::Serialize<
        ::rkyv::api::high::HighSerializer<
            ::rkyv::util::AlignedVec,
            ::rkyv::ser::allocator::ArenaHandle<'a>,
            ::rkyv::rancor::Error,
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
/// canary for inline layout, not proof of the out-of-line archived graph. This
/// check is for structs, not enums.
#[doc(hidden)]
pub const fn assert_archived_size_sum<T: Storable>(field_size_sum: usize) {
    let archived_size = ::core::mem::size_of::<::rkyv::Archived<T>>();
    ::const_panic::concat_assert!(
        archived_size == field_size_sum,
        "\narchived struct layout does not match its declared fields",
        "\narchived size: ",
        archived_size,
        "\nsum of archived field sizes: ",
        field_size_sum,
    );
}
