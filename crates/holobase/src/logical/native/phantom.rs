//! Holobase - Native phantom logical type
//! ========================================
//!
//! Implements storage and ordering for marker-only phantom data.
//!
//! Zero bytes and one logical value, like [`unit`](super::unit), and carrying
//! the same consequences: ordered because equality is identity, and refused as
//! a `Vec` element because a count of nothing cannot be recovered.
//!
//! `T` is deliberately absent from the schema id. A phantom marks a Rust type
//! parameter that has no stored representation, so `PhantomData<A>` and
//! `PhantomData<B>` are the same column shape, and changing the parameter does
//! not change the persistent identity of a record containing it.
//!
//! `T` is not required to be storable, since nothing about it is stored.

use super::*;

impl<T: ?Sized + 'static> RkyvAdmitted for PhantomData<T> {
    const STRUCTURE_CHECK: () = ();
}

impl<T: ?Sized> Sealed for PhantomData<T> {}

impl<T: ?Sized + 'static> Storable for PhantomData<T> {
    const SCHEMA: &'static Schema = &Schema::Leaf("phantom");
    const FIXED_WIDTH: Option<usize> = Some(0);
    type Input = Self;
    type Owned = Self;
    type View<'a> = Self;
    type Bytes<'a> = &'a [u8];
    type FieldView<'a> = Self;

    fn as_input(&self) -> &Self::Input {
        self
    }

    fn bytes(_: &Self::Input) -> Result<Self::Bytes<'_>, CodecErr> {
        Ok(&[])
    }

    fn view(bytes: &[u8]) -> Self::View<'_> {
        if !bytes.is_empty() {
            Damaged::panic("a phantom has bytes");
        }

        PhantomData
    }

    fn to_owned(view: Self::View<'_>) -> Self::Owned {
        view
    }

    fn view_field(field: &::rkyv::Archived<Self>) -> Self::FieldView<'_> {
        *field
    }
}

// One logical value, like unit.
impl<T: ?Sized + 'static> Orderable for PhantomData<T> {
    fn cmp_key(left: &[u8], right: &[u8]) -> core::cmp::Ordering {
        Self::view(left);
        Self::view(right);
        core::cmp::Ordering::Equal
    }

    fn cmp_archived(
        _left: &::rkyv::Archived<Self>,
        _right: &::rkyv::Archived<Self>,
    ) -> core::cmp::Ordering {
        core::cmp::Ordering::Equal
    }
}

const _: () = assert_storable::<PhantomData<()>>();
