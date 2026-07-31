//! RedbDber - Root storage
//! =========================
//!
//! Defines root encoding, decoding, reconstruction, and persistent logical
//! schema identity. Hidden implementation traits establish archived placement
//! safety.
//!
//! [`schema`] owns the schema vocabulary, [`order`](super::order) owns
//! comparison, this module owns root storage, and [`native`](super::native)
//! owns the audited foreign-type floor.
//!
//! Structural roots omit their Rust type name from [`SchemaId`]. Newtype roots
//! include their definition-qualified name while encoding the inner root bytes.

use super::*;

/// How one table-column root is stored, read, and reconstructed.
///
/// Comparison is [`Ordered`](super::order::Ordered), which a stored type
/// implements only when it has something to compare.
///
/// Native roots are implemented in [`native`](super::native). The
/// `#[redbdber]` attribute emits this impl for archived user roots. Those two
/// are the whole population: the trait is [sealed](super::sealed), so a foreign
/// type is stored by wrapping it in a record rather than by implementing this
/// by hand.
///
/// The seal is what makes the [`RkyvAdmitted`](crate::__private::RkyvAdmitted)
/// safety claim mechanical. Its `STRUCTURE_CHECK` is the one thing no assertion
/// can verify, and a hand-written impl was the only way to get that wrong, so
/// closing this trait moves the claim from author-promised to macro-derived.
///
/// Every stored root names exactly one schema shape. That identity is what redb
/// validates when opening a column.
#[diagnostic::on_unimplemented(
    message = "`{Self}` does not implement `Storable`",
    label = "this representation-bearing type must implement `Storable`"
)]
pub trait Storable: crate::__private::RkyvAdmitted + Sealed + 'static {
    /// Caller-facing payload: what `insert`/`get` traffic in. Usually `Self`;
    /// `String` accepts `str` so a caller never has to own one to look one up.
    /// It stays an associated type so a future type-level tag (versioning, an
    /// aligned-copy opt-in) can split the stored type from the payload
    /// without changing the table API.
    type Input: ?Sized + 'static;
    type Owned: 'static;
    type View<'a>: 'a
    where
        Self: 'a;
    type Bytes<'a>: AsRef<[u8]> + 'a
    where
        Self: 'a;
    /// The one persistent schema shape of this type.
    type Schema: SchemaId;

    /// Appends this type's persistent schema id to `output`.
    fn write_schema_id(output: &mut String) {
        Self::Schema::write_schema_id(output);
    }

    /// Renders this type's persistent schema id.
    fn schema_id() -> String {
        let mut output = String::new();
        Self::write_schema_id(&mut output);
        output
    }

    /// Borrows a stored value as the payload [`bytes`](Self::bytes) accepts.
    ///
    /// A container holds elements as `Self`, but encodes each one through its
    /// `Input`, so it needs this bridge to get from one to the other. For a
    /// type whose `Input` is `Self` this is the identity; `String` hands back
    /// its `str`.
    fn as_input(&self) -> &Self::Input;

    /// The encoded byte length, when every value of this type shares one.
    ///
    /// redb takes this as a page-layout parameter, not a hint: a fixed-width
    /// column stores no per-entry offsets. A container also reads it to decide
    /// whether its elements need length prefixes, so a type that reports a
    /// width must encode to exactly that many bytes.
    fn fixed_width() -> Option<usize> {
        None
    }

    fn bytes(value: &Self::Input) -> Result<Self::Bytes<'_>, CodecErr>;

    #[track_caller]
    fn bytes_or_panic(value: &Self::Input) -> Self::Bytes<'_> {
        match Self::bytes(value) {
            Ok(bytes) => bytes,
            Err(error) => panic!("{error}"),
        }
    }

    fn view(bytes: &[u8]) -> Result<Self::View<'_>, CodecErr>;

    #[track_caller]
    fn view_or_panic(bytes: &[u8]) -> Self::View<'_> {
        match Self::view(bytes) {
            Ok(view) => view,
            Err(error) => panic!("{error}"),
        }
    }

    fn to_owned(view: Self::View<'_>) -> Result<Self::Owned, CodecErr>;

    #[track_caller]
    fn to_owned_or_panic(view: Self::View<'_>) -> Self::Owned {
        match Self::to_owned(view) {
            Ok(owned) => owned,
            Err(error) => panic!("{error}"),
        }
    }
}
