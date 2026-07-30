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
    FieldValue<Owner, Name>: Storable,
{
    const {
        assert_field_at::<Owner, Name, POSITION, true>();
    }

    <FieldValue<Owner, Name> as Storable>::cmp_archived(
        <Owner as FieldSchema<Name>>::project_archived(left),
        <Owner as FieldSchema<Name>>::project_archived(right),
    )
}

/// Marks a type as safe for the direct redb-backed rkyv path.
///
/// # Safety
///
/// An impl promises that `Archived<Self>` and everything reachable from it can
/// be read from byte-aligned storage under this crate's pinned rkyv config.
///
/// [`assert_storable`] checks the archived root alignment, then evaluates
/// `T::STRUCTURE_CHECK`.
#[doc(hidden)]
pub unsafe trait RkyvAdmitted: ::rkyv::Archive<Archived: Sized> + Sized {
    /// Admits the types reachable from this type's archived form.
    ///
    /// Derived types use this to check fields and variant payloads. Containers
    /// use it to check element types. Leaf types usually use `()`.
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
