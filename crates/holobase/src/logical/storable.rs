//! Holobase - Root storage
//! =========================
//!
//! How a key, a record or a field is encoded and read. Comparison is in
//! [`orderable`](super::orderable), and the supported standard-library types
//! are in [`native`](super::native).

use super::{__private::Damaged, *};

/// A type that can be stored, as a key, a record or a field.
///
/// `#[holobase]` implements this for a struct or an enum, and the supported
/// standard-library types have it already. It is not meant to be implemented by hand,
/// so convert any other type to one of these.
#[diagnostic::on_unimplemented(
    message = "`{Self}` does not implement `Storable`",
    label = "this representation-bearing type must implement `Storable`",
    note = "a struct or an enum of your own needs `#[holobase]`"
)]
pub trait Storable: crate::__private::RkyvAdmitted + Sealed + 'static {
    /// What a caller passes to store or look up a value. It is `Self`, except that a
    /// `String` takes a `str`, a `Vec` takes a slice, and a `Box` takes what its
    /// content takes.
    type Input: ?Sized + 'static;
    type Owned: 'static;
    /// What `view` returns for a key or a record of this type. A newtype is returned as
    /// itself, which copies it. An array, a list, a tuple, an option or a result is
    /// returned as its stored bytes, which [`to_owned`](Self::to_owned) decodes.
    type View<'a>: 'a
    where
        Self: 'a;
    type Bytes<'a>: AsRef<[u8]> + 'a
    where
        Self: 'a;
    /// What the view of a record returns for a field of this type: a plain value such as
    /// `u64` or `&str`, or a reference to rkyv's type for a list, array, record or enum.
    /// A `Box` returns what is inside it. A newtype is returned as itself, which copies it.
    type FieldView<'a>;

    /// The structure of this type. [`schema_id!`](crate::schema_id) renders it as the
    /// text that redb stores.
    const SCHEMA: &'static Schema;

    /// The encoded length in bytes, if every value has the same one. redb and
    /// containers do not store such a length.
    const FIXED_WIDTH: Option<usize> = None;

    // Only root codecs recurse here. Structural records archive their fields together.
    #[doc(hidden)]
    const HAS_ZERO_WIDTH_SEQUENCE: bool = false;

    /// Returns this value as its [`Input`](Self::Input), such as a `String` as a `str`.
    fn as_input(&self) -> &Self::Input;

    fn bytes(value: &Self::Input) -> Result<Self::Bytes<'_>, CodecErr>;

    /// Like [`bytes`](Self::bytes), but avoids a copy or an allocation where it can.
    #[doc(hidden)]
    fn input_bytes(
        value: &Self::Input,
    ) -> Result<impl AsRef<[u8]> + Into<Self::Bytes<'_>> + '_, CodecErr> {
        Self::bytes(value)
    }

    /// Returns a slice of this type as its own encoding, which also sorts bytewise.
    /// Only `u8` has this.
    #[doc(hidden)]
    const BYTE_SLICE: Option<AsByteSlice<Self>> = None;

    /// Reads a stored value. Panics on malformed bytes, but the view of a record checks
    /// a field only when it is read.
    fn view(bytes: &[u8]) -> Self::View<'_>;

    fn to_owned(view: Self::View<'_>) -> Self::Owned;

    fn view_field(field: &::rkyv::Archived<Self>) -> Self::FieldView<'_>;

    /// Rebuilds a value from a reference to rkyv's type, such as a list in a record or
    /// an element of the list.
    fn from_archived(archived: &::rkyv::Archived<Self>) -> Self {
        let Ok(value) = ::rkyv::deserialize::<Self, Damaged>(archived);

        value
    }
}

type AsByteSlice<T> = fn(&[T]) -> &[u8];
