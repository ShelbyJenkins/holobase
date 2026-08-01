//! RedbDber - Native result logical types
//! ========================================
//!
//! Implements variant schemas, storage, and ordering for result values.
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

/// Splits a stored result into its tag and its payload bytes.
fn split(bytes: &[u8]) -> Result<(bool, &[u8]), CodecErr> {
    match bytes.split_first() {
        Some((&OK, rest)) => Ok((true, rest)),
        Some((&ERR, rest)) => Ok((false, rest)),
        Some((tag, _)) => Err(CodecErr::new(
            CodecPhase::View,
            format!("invalid result tag byte: {tag}"),
        )),
        None => Err(CodecErr::new(
            CodecPhase::View,
            "result is missing its tag byte".to_owned(),
        )),
    }
}

impl<T, E> Sealed for Result<T, E> {}

impl<T: Storable, E: Storable> VariantSchema<TS!(Ok)> for Result<T, E> {
    type Payload = (T,);
}

impl<T: Storable, E: Storable> VariantSchema<TS!(Err)> for Result<T, E> {
    type Payload = (E,);
}

impl<T: Storable, E: Storable> VariantsSchema for Result<T, E> {
    const VARIANTS: &'static [VariantDesc<Self>] =
        &[VariantDesc::of::<TS!(Ok)>(), VariantDesc::of::<TS!(Err)>()];
}

unsafe impl<T: Storable, E: Storable> RkyvAdmitted for Result<T, E>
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
    const ENCODED: Encoded = variants(Self::VARIANTS);
    const SCHEMA_ID: &'static str = Self::ENCODED.as_str();
    type Input = Self;
    type Owned = Result<T::Owned, E::Owned>;
    type View<'a> = &'a [u8];
    type Bytes<'a> = Vec<u8>;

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

    fn view(bytes: &[u8]) -> Result<Self::View<'_>, CodecErr> {
        split(bytes)?;

        Ok(bytes)
    }

    fn to_owned(view: Self::View<'_>) -> Result<Self::Owned, CodecErr> {
        let (is_ok, payload) = split(view)?;

        if is_ok {
            T::to_owned(T::view(payload)?).map(Ok)
        } else {
            E::to_owned(E::view(payload)?).map(Err)
        }
    }
}

impl<T: Orderable, E: Orderable> Orderable for Result<T, E>
where
    Self: ::rkyv::Archive<
            Archived = ::rkyv::result::ArchivedResult<::rkyv::Archived<T>, ::rkyv::Archived<E>>,
        >,
{
    const ORDER_CHECK: () = {
        assert_ordered::<T>();
        assert_ordered::<E>();
    };

    fn cmp_view(left: &Self::View<'_>, right: &Self::View<'_>) -> core::cmp::Ordering {
        let (left_is_ok, left_payload) = split(left).unwrap_or_else(|error| panic!("{error}"));
        let (right_is_ok, right_payload) = split(right).unwrap_or_else(|error| panic!("{error}"));

        match (left_is_ok, right_is_ok) {
            (true, true) => T::cmp_view(
                &T::view_or_panic(left_payload),
                &T::view_or_panic(right_payload),
            ),
            (true, false) => core::cmp::Ordering::Less,
            (false, true) => core::cmp::Ordering::Greater,
            (false, false) => E::cmp_view(
                &E::view_or_panic(left_payload),
                &E::view_or_panic(right_payload),
            ),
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
