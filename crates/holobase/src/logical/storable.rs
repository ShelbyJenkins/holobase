//! Holobase - Root storage
//! =========================
//!
//! Defines root encoding, decoding, reconstruction, and persistent logical
//! schema identity. Hidden implementation traits establish archived placement
//! safety.
//!
//! [`schema`](crate::schema) owns the schema vocabulary, [`orderable`](super::orderable) owns
//! comparison, this module owns root storage, and [`native`](super::native)
//! owns the audited foreign-type floor.
//!
//! Structural roots omit their Rust type name from their [schema id](crate::schema). Newtype roots
//! have the schema id and the bytes of the inner root.

use super::{__private::Damaged, *};

/// How one table-column root is stored, read, and reconstructed.
///
/// Comparison is [`Orderable`](super::orderable::Orderable).
///
/// Native roots are implemented in [`native`](super::native). The
/// `#[holobase]` attribute emits this impl for archived user roots. Those two
/// are the whole population: the trait is sealed, so a foreign
/// type is stored by wrapping it in a record rather than by implementing this
/// by hand.
///
/// The seal is what makes the [`RkyvAdmitted`](crate::__private::RkyvAdmitted)
/// claim mechanical. Its `STRUCTURE_CHECK` is the one thing no assertion
/// can verify, and a hand-written impl was the only way to get that wrong, so
/// closing this trait moves the claim from author-promised to macro-derived.
///
/// Every stored root names exactly one schema shape. That identity is what redb
/// validates when opening a column.
#[diagnostic::on_unimplemented(
    message = "`{Self}` does not implement `Storable`",
    label = "this representation-bearing type must implement `Storable`",
    note = "for a table record, apply plain `#[holobase]` to the struct"
)]
pub trait Storable: crate::__private::RkyvAdmitted + Sealed + 'static {
    /// Caller-facing payload: what `insert`/`get` traffic in. Usually `Self`;
    /// `String` accepts `str` so a caller never has to own one to look one up.
    /// It stays an associated type so a future type-level tag (versioning, an
    /// aligned-copy opt-in) can split the stored type from the payload
    /// without changing the table API.
    type Input: ?Sized + 'static;
    type Owned: 'static;
    /// What `view` returns for a key or a record of this type. A newtype is returned as
    /// itself, which copies it.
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

    /// This type's composable logical schema.
    ///
    /// Generic implementations refer to their child schemas through this fixed
    /// graph type. A concrete table declaration materializes the graph into an
    /// exact persistent id with [`schema_id!`](crate::schema_id).
    const SCHEMA: &'static Schema;

    /// The encoded byte length, when every value of this type shares one.
    ///
    /// redb takes this as a page-layout parameter, not a hint: a fixed-width
    /// column stores no per-entry offsets. A container also reads it to decide
    /// whether its elements need length prefixes, so a type that reports a
    /// width must encode to exactly that many bytes.
    const FIXED_WIDTH: Option<usize> = None;

    // Only root codecs recurse here. Structural records archive their fields together.
    #[doc(hidden)]
    const HAS_ZERO_WIDTH_SEQUENCE: bool = false;

    /// Borrows a stored value as the payload [`bytes`](Self::bytes) accepts.
    ///
    /// A container holds elements as `Self`, but encodes each one through its
    /// `Input`, so it needs this bridge to get from one to the other. For a
    /// type whose `Input` is `Self` this is the identity; `String` hands back
    /// its `str`.
    fn as_input(&self) -> &Self::Input;

    fn bytes(value: &Self::Input) -> Result<Self::Bytes<'_>, CodecErr>;

    /// The same encoding as `bytes`, borrowing the input when ownership is unnecessary.
    #[doc(hidden)]
    fn input_bytes(
        value: &Self::Input,
    ) -> Result<impl AsRef<[u8]> + Into<Self::Bytes<'_>> + '_, CodecErr> {
        Self::bytes(value)
    }

    /// Only `u8` can lend a slice as the complete frame in bytewise key order.
    #[doc(hidden)]
    const BYTE_SLICE: Option<AsByteSlice<Self>> = None;

    /// Panics on malformed bytes, like everything that reads them. The view of a record
    /// checks a field only when it is read.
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
