//! Holobase - Native phantom logical type
//! ========================================
//!
//! Stored as no bytes, like [`unit`](super::unit). `T` need not be storable and
//! is not part of the schema id, so changing it does not change the stored
//! type.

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
