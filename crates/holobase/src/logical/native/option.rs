//! Holobase - Native optional logical types
//! ========================================
//!
//! Implements storage and ordering for optional values.
//!
//! One tag byte, then the contained value's own encoding. The payload runs to
//! the end of the buffer, so unlike a frame element it needs no length prefix
//! of its own.
//!
//! `None` is padded out to the contained width when that width is fixed, so
//! `Option<u64>` stays fixed-width at nine bytes rather than costing the column
//! its layout for the sake of one byte. The padding must be zero.
//!
//! Ordering puts `None` before `Some`, matching `Ord` for `Option`.

use super::*;

const NONE: u8 = 0;
const SOME: u8 = 1;

/// Splits the tag off a stored option and returns the bytes of its value.
fn split<T: Storable>(bytes: &[u8]) -> Option<&[u8]> {
    match bytes.split_first() {
        // The tag of a `Some` can be damaged, and then its value follows.
        Some((&NONE, rest))
            if rest.len() == T::FIXED_WIDTH.unwrap_or(0) && rest.iter().all(|&byte| byte == 0) =>
        {
            None
        }
        Some((&SOME, rest)) if T::FIXED_WIDTH.is_none_or(|width| rest.len() == width) => Some(rest),
        _ => Damaged::panic("invalid option"),
    }
}

impl<T: Storable> RkyvAdmitted for Option<T>
where
    Self: ::rkyv::Archive<Archived = ::rkyv::option::ArchivedOption<::rkyv::Archived<T>>>,
{
    const STRUCTURE_CHECK: () = {
        assert_storable::<T>();
    };
}

impl<T> Sealed for Option<T> {}

impl<T: Storable> Storable for Option<T>
where
    Self: ::rkyv::Archive<Archived = ::rkyv::option::ArchivedOption<::rkyv::Archived<T>>>,
{
    const SCHEMA: &'static Schema = &Schema::Optional(T::SCHEMA);
    const HAS_ZERO_WIDTH_SEQUENCE: bool = T::HAS_ZERO_WIDTH_SEQUENCE;
    const FIXED_WIDTH: Option<usize> = match T::FIXED_WIDTH {
        Some(width) => Some(width + 1),
        None => None,
    };
    type Input = Self;
    type Owned = Option<T::Owned>;
    type View<'a> = &'a [u8];
    type Bytes<'a> = Vec<u8>;
    type FieldView<'a> = Option<T::FieldView<'a>>;

    fn as_input(&self) -> &Self::Input {
        self
    }

    fn bytes(value: &Self::Input) -> Result<Self::Bytes<'_>, CodecErr> {
        const {
            assert_storable::<Self>();
        }

        let mut output = Vec::with_capacity(T::FIXED_WIDTH.unwrap_or(0) + 1);

        match value {
            Some(value) => {
                output.push(SOME);
                output.extend_from_slice(T::input_bytes(value.as_input())?.as_ref());
            }
            None => {
                output.push(NONE);
                output.resize(T::FIXED_WIDTH.unwrap_or(0) + 1, 0);
            }
        }

        Ok(output)
    }

    fn view(bytes: &[u8]) -> Self::View<'_> {
        split::<T>(bytes);

        bytes
    }

    fn to_owned(view: Self::View<'_>) -> Self::Owned {
        split::<T>(view).map(|value| T::to_owned(T::view(value)))
    }

    fn view_field(field: &::rkyv::Archived<Self>) -> Self::FieldView<'_> {
        field.as_ref().map(T::view_field)
    }
}

impl<T: Orderable> Orderable for Option<T>
where
    Self: ::rkyv::Archive<Archived = ::rkyv::option::ArchivedOption<::rkyv::Archived<T>>>,
{
    fn cmp_key(left: &[u8], right: &[u8]) -> core::cmp::Ordering {
        match (split::<T>(left), split::<T>(right)) {
            (None, None) => core::cmp::Ordering::Equal,
            (None, Some(_)) => core::cmp::Ordering::Less,
            (Some(_), None) => core::cmp::Ordering::Greater,
            (Some(left), Some(right)) => T::cmp_key(left, right),
        }
    }

    fn cmp_archived(
        left: &::rkyv::Archived<Self>,
        right: &::rkyv::Archived<Self>,
    ) -> core::cmp::Ordering {
        match (left.as_ref(), right.as_ref()) {
            (None, None) => core::cmp::Ordering::Equal,
            (None, Some(_)) => core::cmp::Ordering::Less,
            (Some(_), None) => core::cmp::Ordering::Greater,
            (Some(left), Some(right)) => T::cmp_archived(left, right),
        }
    }

    #[inline(always)]
    fn cmp_key_part(
        left: &StoredPart<'_, ::rkyv::Archived<Self>>,
        right: &StoredPart<'_, ::rkyv::Archived<Self>>,
    ) -> core::cmp::Ordering {
        // rkyv writes the same tag byte, then the value.
        match (left.part::<u8>(0).bytes(), right.part::<u8>(0).bytes()) {
            ([NONE], [NONE]) => core::cmp::Ordering::Equal,
            ([NONE], [SOME]) => core::cmp::Ordering::Less,
            ([SOME], [NONE]) => core::cmp::Ordering::Greater,
            ([SOME], [SOME]) => T::cmp_key_part(&left.part(1), &right.part(1)),
            _ => Damaged::panic("invalid option"),
        }
    }
}

const _: () = assert_storable::<Option<u8>>();
