//! RedbDber - Root storage and archived comparison
//! ===================================================
//!
//! Defines root encoding, decoding, reconstruction, comparison, and persistent
//! logical schema identity. [`RkyvAdmitted`] separately establishes that an
//! archived type and everything reachable from it require only byte alignment.
//!
//! [`schema`] owns the schema vocabulary, this module owns root storage and
//! admission contracts, and [`native`](super::native) owns the audited
//! foreign-type floor. `#[redbdber]` emits the structural contracts, while
//! `#[redbdber(admitted)]` emits controlled admission only.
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
/// [`SchemaId`] is a supertrait because every stored root has a persistent
/// identity: it is what redb validates the column against on open. Nothing can
/// be stored without being able to say what it is.
pub trait Storable: SchemaId + 'static {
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
    /// transitive. When `Self` also implements [`ArchivedOrd`], root and
    /// archived comparison must agree.
    fn cmp_view(left: &Self::View<'_>, right: &Self::View<'_>) -> core::cmp::Ordering;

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
