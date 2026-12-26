//! Holobase - Native string logical type
//! ========================================
//!
//! Implements storage and ordering for owned UTF-8 strings.
//!
//! The one variable-width leaf, and the one whose stored bytes are its content:
//! `Bytes` borrows the caller's `str` and encoding copies nothing. Because
//! UTF-8 sorts bytewise the way it sorts by code point, comparison is a byte
//! comparison with nothing decoded.
//!
//! `Input` is `str` rather than `String`, so looking a row up by name does not
//! require allocating one first. `as_input` exists for the case where a
//! container holds `String` elements and has to reach the `str` inside.
//!
//! Being variable-width, a string carries a length prefix inside a container
//! frame, and gives no fixed width to a column it appears in.

use super::*;

impl Sealed for String {}

impl Storable for String {
    const SCHEMA: &'static Schema = &Schema::Leaf("string");
    type Input = str;
    type Owned = String;
    type View<'a> = &'a str;
    type Bytes<'a> = &'a str;
    type FieldView<'a> = &'a str;

    fn as_input(&self) -> &Self::Input {
        self.as_str()
    }

    fn bytes(value: &Self::Input) -> Result<Self::Bytes<'_>, CodecErr> {
        Ok(value)
    }

    fn view(bytes: &[u8]) -> Self::View<'_> {
        ::core::str::from_utf8(bytes).unwrap_or_else(|error| Damaged::panic(error))
    }

    fn to_owned(view: Self::View<'_>) -> Self::Owned {
        view.to_owned()
    }

    fn view_field(field: &::rkyv::Archived<Self>) -> Self::FieldView<'_> {
        field.as_str()
    }
}

impl RkyvAdmitted for String {
    const STRUCTURE_CHECK: () = ();
}

impl Orderable for String {
    fn cmp_key(left: &[u8], right: &[u8]) -> core::cmp::Ordering {
        left.cmp(right)
    }

    fn cmp_view(left: &Self::View<'_>, right: &Self::View<'_>) -> core::cmp::Ordering {
        (*left).cmp(*right)
    }

    fn cmp_archived(
        left: &::rkyv::Archived<Self>,
        right: &::rkyv::Archived<Self>,
    ) -> core::cmp::Ordering {
        left.as_bytes().cmp(right.as_bytes())
    }

    #[inline(always)]
    fn cmp_key_part(
        left: &StoredPart<'_, ::rkyv::Archived<Self>>,
        right: &StoredPart<'_, ::rkyv::Archived<Self>>,
    ) -> core::cmp::Ordering {
        left.text().cmp(right.text())
    }
}

const _: () = assert_storable::<String>();
