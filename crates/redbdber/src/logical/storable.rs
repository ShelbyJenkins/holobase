use core::marker::PhantomData;

/// Which leg of the round-trip a serialization error occurred on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodecPhase {
    Bytes,
    View,
    ToOwned,
}

impl core::fmt::Display for CodecPhase {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            CodecPhase::Bytes => "bytes",
            CodecPhase::View => "view",
            CodecPhase::ToOwned => "to_owned",
        })
    }
}

/// A (de)serialization failure for a stored value.
#[derive(Debug, thiserror::Error)]
#[error("storable codec failed during {phase}: {message}")]
pub struct CodecError {
    pub phase: CodecPhase,
    pub message: String,
}

impl CodecError {
    /// Public (was `pub(super)`): `Storable` impls are authored downstream
    /// now, and they need to construct their own errors.
    pub fn new(phase: CodecPhase, message: String) -> Self {
        Self { phase, message }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StorageId(String);

impl StorageId {
    pub(crate) const KEY: &'static str = "STORAGE_ID:";

    fn new(id: &'static str) -> Self {
        debug_assert!(
            !id.is_empty() && !id.contains('{') && !id.contains('}') && !id.contains(Self::KEY),
            "This exists to prove that the id should never be empty or contain '{{', '}}', or the key."
        );
        Self(id.to_owned())
    }

    pub(crate) fn try_from_encoded(value: &str) -> Option<Self> {
        debug_assert!(
            !value.contains('{') && !value.contains('}'),
            "This exists to prove that the value should never contain '{{', or '}}'."
        );
        let id = match value.strip_prefix(Self::KEY) {
            Some(spec) => spec,
            None => return None, // not an storage id
        };

        debug_assert!(
            !id.is_empty(),
            "This exists to prove that the id should never be empty."
        );

        Some(Self(id.to_owned()))
    }

    pub(crate) fn encoded(&self) -> String {
        format!("{}{}", Self::KEY, &self.0)
    }
}

/// What a table column is parameterised over: how one payload type is stored
/// as opaque bytes and read back — fallibly — as a borrowed view or an owned
/// value.
///
/// Implemented once per concrete type, by hand:
/// - native types are implemented in this crate ([`native`](super::native)),
/// - rkyv payload types are implemented downstream, next to their derives and
///   their admission (see [`admission`](super::admission) for the pattern).
///
/// Deliberately unsealed: downstream impls are the point.
pub trait Storable: 'static {
    /// Caller-facing payload: what `insert`/`get` traffic in. With no codec
    /// wrapper in the design this is always `Self` today; it stays an
    /// associated type so a future type-level tag (versioning, an
    /// aligned-copy opt-in) can split the stored spec from the payload
    /// without changing the table API.
    type Input: ?Sized + 'static;
    type Owned: 'static;
    type View<'a>: 'a
    where
        Self: 'a;
    type Bytes<'a>: AsRef<[u8]> + 'a
    where
        Self: 'a;

    fn fixed_width() -> Option<usize> {
        None
    }

    fn bytes(value: &Self::Input) -> Result<Self::Bytes<'_>, CodecError>;

    #[track_caller]
    fn bytes_or_panic(value: &Self::Input) -> Self::Bytes<'_> {
        match Self::bytes(value) {
            Ok(bytes) => bytes,
            Err(error) => panic!("{error}"),
        }
    }

    fn view(bytes: &[u8]) -> Result<Self::View<'_>, CodecError>;

    #[track_caller]
    fn view_or_panic(bytes: &[u8]) -> Self::View<'_> {
        match Self::view(bytes) {
            Ok(view) => view,
            Err(error) => panic!("{error}"),
        }
    }

    fn to_owned(view: Self::View<'_>) -> Result<Self::Owned, CodecError>;

    #[track_caller]
    fn to_owned_or_panic(view: Self::View<'_>) -> Self::Owned {
        match Self::to_owned(view) {
            Ok(owned) => owned,
            Err(error) => panic!("{error}"),
        }
    }
}

/// A validated logical type name: non-empty, `[a-z0-9-]` only.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct LogicalTypeName(&'static str);

impl LogicalTypeName {
    pub const fn new(name: &'static str) -> Self {
        let bytes = name.as_bytes();

        assert!(!bytes.is_empty(), "logical type name must be non-empty");

        let mut i = 0;
        while i < bytes.len() {
            let b = bytes[i];
            let ok = matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'-');
            assert!(ok, "logical type name must be lowercase [a-z0-9-]");
            i += 1;
        }

        Self(name)
    }

    pub const fn as_str(&self) -> &'static str {
        self.0
    }
}

impl core::fmt::Display for LogicalTypeName {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.0)
    }
}

/// redb sees every storable column as opaque bytes; the [`Storable`] impl
/// does the rest.
///
/// This wrapper exists because a `Storable` type cannot implement
/// `redb::Value` directly (foreign trait, bare type parameter — orphan rule;
/// and redb already implements `Value` for the native types). It also keeps
/// redb's infallible, eager `from_bytes` a no-op so that all real decoding
/// happens in the logical layer, where errors have somewhere to go.
#[doc(hidden)]
pub struct StorableBytes<S: Storable + ?Sized>(PhantomData<fn() -> *const S>);

impl<S: Storable + ?Sized> core::fmt::Debug for StorableBytes<S> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("StorableBytes")
    }
}

impl<S: Storable + ?Sized> ::redb::Value for StorableBytes<S> {
    type SelfType<'a>
        = &'a [u8]
    where
        Self: 'a;
    type AsBytes<'a>
        = &'a [u8]
    where
        Self: 'a;

    fn fixed_width() -> Option<usize> {
        S::fixed_width()
    }

    fn from_bytes<'a>(data: &'a [u8]) -> Self::SelfType<'a>
    where
        Self: 'a,
    {
        data
    }

    fn as_bytes<'a, 'b: 'a>(value: &'a Self::SelfType<'b>) -> Self::AsBytes<'a>
    where
        Self: 'b,
    {
        *value
    }

    fn type_name() -> ::redb::TypeName {
        const NAME: LogicalTypeName = LogicalTypeName::new("logical-bytes");
        ::redb::TypeName::new(NAME.as_str())
    }
}

// No `redb::Key` impl: ordering/keys are deferred, so `StorableBytes<S>` is
// value-position only until that lands.

/// Typed, lazy read access over a stored value's bytes.
pub struct StorableAccess<'a, S: Storable + ?Sized> {
    guard: ::redb::AccessGuard<'a, StorableBytes<S>>,
}

impl<'a, S: Storable + ?Sized> StorableAccess<'a, S> {
    pub fn new(guard: ::redb::AccessGuard<'a, StorableBytes<S>>) -> Self {
        Self { guard }
    }

    pub fn view(&self) -> Result<S::View<'_>, CodecError> {
        S::view(self.guard.value())
    }

    #[track_caller]
    pub fn view_or_panic(&self) -> S::View<'_> {
        S::view_or_panic(self.guard.value())
    }

    pub fn to_owned(&self) -> Result<S::Owned, CodecError> {
        S::to_owned(self.view()?)
    }

    #[track_caller]
    pub fn to_owned_or_panic(&self) -> S::Owned {
        S::to_owned_or_panic(self.view_or_panic())
    }
}
