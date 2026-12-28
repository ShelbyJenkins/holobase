//! Holobase - Native boxed logical types
//! ========================================
//!
//! Stored exactly like the value inside, but its schema id is `box(..)`. Adding
//! or removing a box therefore changes the stored type.

use super::*;

impl<T: Storable> RkyvAdmitted for Box<T>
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
    const SCHEMA: &'static Schema = &Schema::Boxed(T::SCHEMA);
    const HAS_ZERO_WIDTH_SEQUENCE: bool = T::HAS_ZERO_WIDTH_SEQUENCE;
    const FIXED_WIDTH: Option<usize> = T::FIXED_WIDTH;
    type Input = T::Input;
    type Owned = Box<T::Owned>;
    type View<'a> = T::View<'a>;
    type Bytes<'a> = T::Bytes<'a>;
    type FieldView<'a> = T::FieldView<'a>;

    fn as_input(&self) -> &Self::Input {
        (**self).as_input()
    }

    fn bytes(value: &Self::Input) -> Result<Self::Bytes<'_>, CodecErr> {
        T::bytes(value)
    }

    fn input_bytes(
        value: &Self::Input,
    ) -> Result<impl AsRef<[u8]> + Into<Self::Bytes<'_>> + '_, CodecErr> {
        T::input_bytes(value)
    }

    fn view(bytes: &[u8]) -> Self::View<'_> {
        T::view(bytes)
    }

    fn to_owned(view: Self::View<'_>) -> Self::Owned {
        Box::new(T::to_owned(view))
    }

    fn view_field(field: &::rkyv::Archived<Self>) -> Self::FieldView<'_> {
        T::view_field(field.as_ref())
    }
}

impl<T: Orderable> Orderable for Box<T>
where
    Self: ::rkyv::Archive<Archived = ::rkyv::boxed::ArchivedBox<::rkyv::Archived<T>>>,
{
    fn cmp_key(left: &[u8], right: &[u8]) -> core::cmp::Ordering {
        T::cmp_key(left, right)
    }

    fn cmp_archived(
        left: &::rkyv::Archived<Self>,
        right: &::rkyv::Archived<Self>,
    ) -> core::cmp::Ordering {
        T::cmp_archived(left.as_ref(), right.as_ref())
    }
}

const _: () = assert_storable::<Box<u8>>();
