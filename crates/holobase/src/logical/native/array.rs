//! Holobase - Native array logical types
//! ========================================
//!
//! Stored as its elements in a [`frame`](super::frame). Their number is part of
//! the type, so an array of fixed-width elements has a fixed width too.

use super::*;

impl<T: Storable, const N: usize> RkyvAdmitted for [T; N]
where
    Self: ::rkyv::Archive<Archived = [::rkyv::Archived<T>; N]>,
{
    const STRUCTURE_CHECK: () = {
        assert_storable::<T>();
    };
}

impl<T, const N: usize> Sealed for [T; N] {}

impl<T: Storable, const N: usize> Storable for [T; N]
where
    Self: ::rkyv::Archive<Archived = [::rkyv::Archived<T>; N]>,
{
    const SCHEMA: &'static Schema = &Schema::Array {
        item: T::SCHEMA,
        length: N,
    };
    const HAS_ZERO_WIDTH_SEQUENCE: bool = T::HAS_ZERO_WIDTH_SEQUENCE;
    const FIXED_WIDTH: Option<usize> = match T::FIXED_WIDTH {
        Some(width) => Some(width * N),
        None => None,
    };
    type Input = Self;
    type Owned = [T::Owned; N];
    type View<'a> = &'a [u8];
    type Bytes<'a> = Vec<u8>;
    type FieldView<'a> = &'a ::rkyv::Archived<Self>;

    fn as_input(&self) -> &Self::Input {
        self
    }

    fn bytes(value: &Self::Input) -> Result<Self::Bytes<'_>, CodecErr> {
        Ok(Self::input_bytes(value)?.into())
    }

    fn input_bytes(
        value: &Self::Input,
    ) -> Result<impl AsRef<[u8]> + Into<Self::Bytes<'_>> + '_, CodecErr> {
        const {
            assert_storable::<Self>();
        }
        frame::encode_slice(value)
    }

    fn view(bytes: &[u8]) -> Self::View<'_> {
        let mut frame = Frame::new(bytes);
        for _ in 0..N {
            frame.take::<T>();
        }
        frame.finish();

        bytes
    }

    fn to_owned(view: Self::View<'_>) -> Self::Owned {
        let mut frame = Frame::new(view);

        core::array::from_fn(|_| T::to_owned(T::view(frame.take::<T>())))
    }

    fn view_field(field: &::rkyv::Archived<Self>) -> Self::FieldView<'_> {
        field
    }
}

impl<T: Orderable, const N: usize> Orderable for [T; N]
where
    Self: ::rkyv::Archive<Archived = [::rkyv::Archived<T>; N]>,
{
    fn cmp_key(left: &[u8], right: &[u8]) -> core::cmp::Ordering {
        if T::BYTE_SLICE.is_some() {
            return left.cmp(right);
        }

        let mut left = Frame::new(left);
        let mut right = Frame::new(right);

        for _ in 0..N {
            let ordering = frame::cmp_next::<T>(&mut left, &mut right);
            if ordering != core::cmp::Ordering::Equal {
                return ordering;
            }
        }

        core::cmp::Ordering::Equal
    }

    fn cmp_archived(
        left: &::rkyv::Archived<Self>,
        right: &::rkyv::Archived<Self>,
    ) -> core::cmp::Ordering {
        for (left, right) in left.iter().zip(right) {
            let ordering = T::cmp_archived(left, right);
            if ordering != core::cmp::Ordering::Equal {
                return ordering;
            }
        }

        core::cmp::Ordering::Equal
    }
}

const _: () = assert_storable::<[u8; 1]>();
