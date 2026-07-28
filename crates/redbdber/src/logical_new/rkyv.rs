use super::*;

/// A [`Storable`] whose decoded view borrows its archived root.
#[doc(hidden)]
pub trait ArchivedView: Storable + RkyvAdmitted {
    /// Preserves the lifetime carried by a decoded archived-root view.
    fn as_archived<'view>(view: Self::View<'view>) -> &'view ::rkyv::Archived<Self>;
}

/// Archived-position capability for logical comparison.
#[doc(hidden)]
pub trait ArchivedOrd: RkyvAdmitted {
    /// Compares two archived field values.
    ///
    /// `Equal` means logical comparison equality, not archived-byte equality.
    /// Implementations must be deterministic, total, antisymmetric, and
    /// transitive.
    fn cmp_archived_field(
        left: &::rkyv::Archived<Self>,
        right: &::rkyv::Archived<Self>,
    ) -> core::cmp::Ordering;
}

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
    FieldValue<Owner, Name>: ArchivedOrd,
{
    const {
        assert_field_at::<Owner, Name, POSITION, true>();
    }

    <FieldValue<Owner, Name> as ArchivedOrd>::cmp_archived_field(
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
/// `assert_admitted::<T>()` is the compile-time gate. Call it in a `const`
/// context anywhere `T` is accepted into this path. It checks the archived root
/// alignment, then evaluates `T::STRUCTURE_CHECK`.
///
/// Nested structs and enums should use `#[redbdber(admitted)]`. Manual unsafe
/// impls must audit the archived shape and admit every reachable field, element,
/// or payload type through `STRUCTURE_CHECK`.
pub unsafe trait RkyvAdmitted: ::rkyv::Archive<Archived: Sized> + Sized {
    /// Admits the types reachable from this type's archived form.
    ///
    /// Derived types use this to check fields and variant payloads. Containers
    /// use it to check element types. Leaf types usually use `()`.
    ///
    /// Do not check `Self` here; `assert_admitted::<Self>()` does that.
    const STRUCTURE_CHECK: ();
}

trait RkyvAdmissionGate: RkyvAdmitted {
    const CHECK: () = {
        let archived_align = ::core::mem::align_of::<::rkyv::Archived<Self>>();

        ::const_panic::concat_assert!(
            archived_align == 1,
            "\ntype is not admissible on the direct redb rkyv path",
            "\nrequired alignment: 1",
            "\narchived alignment: ",
            archived_align,
        );
        let () = <Self as RkyvAdmitted>::STRUCTURE_CHECK;
    };
}

impl<T: RkyvAdmitted> RkyvAdmissionGate for T {}

/// Compile-time gate for the direct rkyv path.
///
/// Checks that `Archived<T>` needs only byte alignment, then checks the
/// reachable structure declared by `T`. The controlled attributes emit this
/// gate as an eager witness and at archived root codec entry points.
pub const fn assert_admitted<T: RkyvAdmitted>() {
    let () = <T as RkyvAdmissionGate>::CHECK;
}

/// Checks that a derived archived struct has the expected inline layout.
///
/// The controlled macro passes the sum of the archived field sizes. The check
/// assumes its generated align-one archived struct has no hidden fields or
/// padding and fails closed if rustc or rkyv changes that assumption. It is a
/// canary for inline layout, not proof of the out-of-line archived graph. This
/// check is for structs, not enums.
pub const fn assert_archived_size_sum<T: RkyvAdmitted>(field_size_sum: usize) {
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
