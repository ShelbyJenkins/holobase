//! RedbDber - Native boxed logical types
//! ========================================
//!
//! Implements storage and ordering for boxed values.
//!
//! A box is transparent at the root: it stores its pointee's encoding byte for
//! byte, borrows its pointee's view, and inherits its fixed width. Indirection
//! is a Rust representation choice, and a column has no representation to
//! indirect through, so nothing about it reaches storage.
//!
//! It is not transparent when archived. `ArchivedBox` is a relative pointer to
//! an out-of-line pointee, so a boxed *field* costs a pointer and a hop that
//! the same field unboxed would not. As a column type it is therefore never
//! preferable to its pointee, and exists here only so that a type reachable
//! through a box is not blocked from being stored.

use super::*;

unsafe impl<T: Storable> RkyvAdmitted for Box<T>
where
    Self: ::rkyv::Archive<Archived = ::rkyv::boxed::ArchivedBox<::rkyv::Archived<T>>>,
{
    const STRUCTURE_CHECK: () = {
        assert_storable::<T>();
    };
}

impl<T> Sealed for Box<T> {}

impl<T: Storable> Storable for Box<T>
where
    Self: ::rkyv::Archive<Archived = ::rkyv::boxed::ArchivedBox<::rkyv::Archived<T>>>,
{
    const ENCODED: Encoded = boxed(T::SCHEMA_ID);
    const SCHEMA_ID: &'static str = Self::ENCODED.as_str();
    type Input = T::Input;
    type Owned = Box<T::Owned>;
    type View<'a> = T::View<'a>;
    type Bytes<'a> = T::Bytes<'a>;

    fn as_input(&self) -> &Self::Input {
        (**self).as_input()
    }

    fn fixed_width() -> Option<usize> {
        T::fixed_width()
    }

    fn bytes(value: &Self::Input) -> Result<Self::Bytes<'_>, CodecErr> {
        T::bytes(value)
    }

    fn view(bytes: &[u8]) -> Result<Self::View<'_>, CodecErr> {
        T::view(bytes)
    }

    fn to_owned(view: Self::View<'_>) -> Result<Self::Owned, CodecErr> {
        T::to_owned(view).map(Box::new)
    }
}

impl<T: Orderable> Orderable for Box<T>
where
    Self: ::rkyv::Archive<Archived = ::rkyv::boxed::ArchivedBox<::rkyv::Archived<T>>>,
{
    const ORDER_CHECK: () = assert_ordered::<T>();

    unsafe fn view_for_cmp(bytes: &[u8]) -> Self::View<'_> {
        // SAFETY: a box stores its pointee's encoding unchanged, so bytes that
        // satisfy this method's contract for `Box<T>` satisfy it for `T`. No
        // unchecked read happens here; whether one happens at all is `T`'s
        // decision, and `T` states its own reason for it.
        unsafe { T::view_for_cmp(bytes) }
    }

    fn cmp_view(left: &Self::View<'_>, right: &Self::View<'_>) -> core::cmp::Ordering {
        T::cmp_view(left, right)
    }

    fn cmp_archived(
        left: &::rkyv::Archived<Self>,
        right: &::rkyv::Archived<Self>,
    ) -> core::cmp::Ordering {
        T::cmp_archived(left.as_ref(), right.as_ref())
    }
}

const _: () = assert_storable::<Box<u8>>();
