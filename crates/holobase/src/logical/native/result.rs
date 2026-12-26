//! Holobase - Native result logical types
//! ========================================
//!
//! Implements storage and ordering for result values.
//!
//! One tag byte, then the selected side's own encoding, which runs to the end
//! of the buffer. Unlike [`option`](super::option) there is no padding and no
//! fixed width, because the two sides are different types: even when both are
//! fixed-width they are rarely the same width, and a column cannot be fixed at
//! two sizes.
//!
//! Ordering puts `Ok` before `Err`, then compares within the selected side, so
//! the two payload types never compare against each other.

use super::*;

const OK: u8 = 0;
const ERR: u8 = 1;

/// Splits the tag off a stored result and returns the bytes of its side.
fn split(bytes: &[u8]) -> Result<&[u8], &[u8]> {
    match bytes.split_first() {
        Some((&OK, rest)) => Ok(rest),
        Some((&ERR, rest)) => Err(rest),
        _ => Damaged::panic("invalid result"),
    }
}

impl<T, E> Sealed for Result<T, E> {}

impl<T: Storable, E: Storable> RkyvAdmitted for Result<T, E>
where
    Self: ::rkyv::Archive<
            Archived = ::rkyv::result::ArchivedResult<::rkyv::Archived<T>, ::rkyv::Archived<E>>,
        >,
{
    const STRUCTURE_CHECK: () = {
        assert_storable::<T>();
        assert_storable::<E>();
    };
}

impl<T: Storable, E: Storable> Storable for Result<T, E>
where
    Self: ::rkyv::Archive<
            Archived = ::rkyv::result::ArchivedResult<::rkyv::Archived<T>, ::rkyv::Archived<E>>,
        >,
{
    const SCHEMA: &'static Schema = &Schema::Result {
        ok: T::SCHEMA,
        err: E::SCHEMA,
    };
    type Input = Self;
    type Owned = Result<T::Owned, E::Owned>;
    type View<'a> = &'a [u8];
    type Bytes<'a> = Vec<u8>;
    type FieldView<'a> = Result<T::FieldView<'a>, E::FieldView<'a>>;

    fn as_input(&self) -> &Self::Input {
        self
    }

    fn bytes(value: &Self::Input) -> Result<Self::Bytes<'_>, CodecErr> {
        const {
            assert_storable::<Self>();
        }

        let mut output = Vec::new();
        match value {
            Ok(value) => {
                output.push(OK);
                output.extend_from_slice(T::bytes(value.as_input())?.as_ref());
            }
            Err(value) => {
                output.push(ERR);
                output.extend_from_slice(E::bytes(value.as_input())?.as_ref());
            }
        }

        Ok(output)
    }

    fn view(bytes: &[u8]) -> Self::View<'_> {
        let _ = split(bytes);

        bytes
    }

    fn to_owned(view: Self::View<'_>) -> Self::Owned {
        match split(view) {
            Ok(value) => Ok(T::to_owned(T::view(value))),
            Err(value) => Err(E::to_owned(E::view(value))),
        }
    }

    fn view_field(field: &::rkyv::Archived<Self>) -> Self::FieldView<'_> {
        field.as_ref().map(T::view_field).map_err(E::view_field)
    }
}

impl<T: Orderable, E: Orderable> Orderable for Result<T, E>
where
    Self: ::rkyv::Archive<
            Archived = ::rkyv::result::ArchivedResult<::rkyv::Archived<T>, ::rkyv::Archived<E>>,
        >,
{
    fn cmp_key(left: &[u8], right: &[u8]) -> core::cmp::Ordering {
        Self::cmp_view(&left, &right)
    }

    fn cmp_view(left: &Self::View<'_>, right: &Self::View<'_>) -> core::cmp::Ordering {
        match (split(left), split(right)) {
            (Ok(left), Ok(right)) => T::cmp_key(left, right),
            (Ok(_), Err(_)) => core::cmp::Ordering::Less,
            (Err(_), Ok(_)) => core::cmp::Ordering::Greater,
            (Err(left), Err(right)) => E::cmp_key(left, right),
        }
    }

    fn cmp_archived(
        left: &::rkyv::Archived<Self>,
        right: &::rkyv::Archived<Self>,
    ) -> core::cmp::Ordering {
        match (left.as_ref(), right.as_ref()) {
            (Ok(left), Ok(right)) => T::cmp_archived(left, right),
            (Ok(_), Err(_)) => core::cmp::Ordering::Less,
            (Err(_), Ok(_)) => core::cmp::Ordering::Greater,
            (Err(left), Err(right)) => E::cmp_archived(left, right),
        }
    }
}

const _: () = assert_storable::<Result<u8, u8>>();
