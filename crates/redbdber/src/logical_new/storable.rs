//! RedbDber - Root storage and archived comparison
//! ===================================================
//!
//! Defines root encoding, decoding, reconstruction, comparison, and persistent
//! logical schema identity. Hidden implementation traits establish archived
//! placement safety and comparison.
//!
//! [`schema`] owns the schema vocabulary, this module owns root storage, and
//! [`native`](super::native) owns the audited foreign-type floor.
//!
//! Structural roots omit their Rust type name from [`SchemaId`]. Newtype roots
//! include their definition-qualified name while encoding the inner root bytes.

use super::*;

/// How one table-column root is stored, read, reconstructed, and compared.
///
/// Native roots are implemented in [`native`](super::native). The
/// `#[redbdber]` attribute emits this impl for archived user roots. The trait
/// remains deliberately unsealed; manual implementations must keep their schema,
/// codecs, and comparators consistent.
///
/// Every stored root names exactly one schema shape. That identity is what redb
/// validates when opening a column.
#[diagnostic::on_unimplemented(
    message = "`{Self}` does not implement `Storable`",
    label = "this representation-bearing type must implement `Storable`"
)]
pub trait Storable: crate::__private::RkyvAdmitted + 'static {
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

    /// Caller-facing payload: what `insert`/`get` traffic in. With no codec
    /// wrapper in the design this is always `Self` today; it stays an
    /// associated type so a future type-level tag (versioning, an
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

    /// Compares two decoded standalone roots.
    ///
    /// The comparison must be deterministic, total, antisymmetric, and
    /// transitive. Root and archived comparison must agree.
    fn cmp_view(left: &Self::View<'_>, right: &Self::View<'_>) -> core::cmp::Ordering;

    /// Compares two archived occurrences of this type.
    ///
    /// `Equal` means logical comparison equality, not archived-byte equality.
    #[doc(hidden)]
    fn cmp_archived(
        left: &::rkyv::Archived<Self>,
        right: &::rkyv::Archived<Self>,
    ) -> core::cmp::Ordering;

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
