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
//! its layout for the sake of one byte. The padding is never read: the tag
//! decides, and a `None` compares equal to every other `None`.
//!
//! Ordering puts `None` before `Some`, matching `Ord` for `Option`.

use super::*;

const NONE: u8 = 0;
const SOME: u8 = 1;

/// Splits a stored option into its tag and its payload bytes.
fn split<T: Storable>(bytes: &[u8]) -> Result<(bool, &[u8]), CodecErr> {
    let padding = T::FIXED_WIDTH.unwrap_or(0);

    match bytes.split_first() {
        // The tag of a `Some` can be damaged, and then its value follows.
        Some((&NONE, rest)) if rest.len() != padding => Err(CodecErr::new(
            CodecPhase::View,
            format!(
                "a `None` is followed by {} bytes instead of {padding}",
                rest.len(),
            ),
        )),
        Some((&NONE, rest)) => Ok((false, rest)),
        Some((&SOME, rest)) => Ok((true, rest)),
        Some((tag, _)) => Err(CodecErr::new(
            CodecPhase::View,
            format!("invalid option tag byte: {tag}"),
        )),
        None => Err(CodecErr::new(
            CodecPhase::View,
            "option is missing its tag byte".to_owned(),
        )),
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
    const FIXED_WIDTH: Option<usize> = match T::FIXED_WIDTH {
        Some(width) => Some(width + 1),
        None => None,
    };
    type Input = Self;
    type Owned = Option<T::Owned>;
    type View<'a> = &'a [u8];
    type Bytes<'a> = Vec<u8>;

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
                output.extend_from_slice(T::bytes(value.as_input())?.as_ref());
            }
            None => {
                output.push(NONE);
                output.resize(T::FIXED_WIDTH.unwrap_or(0) + 1, 0);
            }
        }

        Ok(output)
    }

    fn view(bytes: &[u8]) -> Result<Self::View<'_>, CodecErr> {
        split::<T>(bytes)?;

        Ok(bytes)
    }

    fn to_owned(view: Self::View<'_>) -> Result<Self::Owned, CodecErr> {
        let (is_some, payload) = split::<T>(view)?;
        if !is_some {
            return Ok(None);
        }

        T::to_owned(T::view(payload)?).map(Some)
    }
}

impl<T: Orderable> Orderable for Option<T>
where
    Self: ::rkyv::Archive<Archived = ::rkyv::option::ArchivedOption<::rkyv::Archived<T>>>,
{
    const ORDER_CHECK: () = assert_ordered::<T>();

    fn cmp_view(left: &Self::View<'_>, right: &Self::View<'_>) -> core::cmp::Ordering {
        let (left_is_some, left_payload) =
            split::<T>(left).unwrap_or_else(|error| panic!("{error}"));
        let (right_is_some, right_payload) =
            split::<T>(right).unwrap_or_else(|error| panic!("{error}"));

        match (left_is_some, right_is_some) {
            (false, false) => core::cmp::Ordering::Equal,
            (false, true) => core::cmp::Ordering::Less,
            (true, false) => core::cmp::Ordering::Greater,
            (true, true) => T::cmp_view(
                &T::view_or_raise(left_payload),
                &T::view_or_raise(right_payload),
            ),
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
        left: &KeyPart<'_, ::rkyv::Archived<Self>>,
        right: &KeyPart<'_, ::rkyv::Archived<Self>>,
    ) -> core::cmp::Ordering {
        // rkyv writes the same tag byte, then the value.
        match (left.part::<u8>(0).bytes(), right.part::<u8>(0).bytes()) {
            ([NONE], [NONE]) => core::cmp::Ordering::Equal,
            ([NONE], [SOME]) => core::cmp::Ordering::Less,
            ([SOME], [NONE]) => core::cmp::Ordering::Greater,
            ([SOME], [SOME]) => T::cmp_key_part(&left.part(1), &right.part(1)),
            _ => CodecErr::raise("invalid option tag"),
        }
    }
}

const _: () = assert_storable::<Option<u8>>();
