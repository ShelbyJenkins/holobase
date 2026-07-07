use super::*;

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

    fn storage_segment() -> String;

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
        ::redb::TypeName::new(&StorageId::new(S::storage_segment()).encoded())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorageId(String);

impl StorageId {
    pub const KEY: &'static str = "STORAGE_ID:";

    /// This exist just for the debug_asserts to prove correct encoding process.
    pub fn new(id: String) -> Self {
        debug_assert!(
            !id.is_empty() && !id.contains('{') && !id.contains('}') && !id.contains(Self::KEY),
            "This exists to prove that the id should never be empty or contain '{{', '}}', or the key."
        );
        Self(id)
    }

    pub fn encoded(&self) -> String {
        format!("{{{}{}}}", Self::KEY, &self.0)
    }

    /// Extracts a `StorageId` from a type name string, returning `None` if no storage id is present.
    /// Errors if the type name is malformed or contains multiple storage ids.
    pub fn try_from_encoded(type_name: &str) -> Option<Self> {
        debug_assert!(
            !type_name.is_empty() && type_name.contains('{') && type_name.contains('}'),
            "This exists to prove that the type name should never be empty and that it must contain '{{', or '}}'."
        );

        let mut storage_id = None;
        let mut rest = type_name;

        while let Some(start) = rest.find('{') {
            rest = &rest[start + 1..];

            let Some(end) = rest.find('}') else {
                panic!("type name contains an unclosed id segment");
            };

            let value = &rest[..end];
            debug_assert!(
                !value.contains('{') && !value.contains('}'),
                "This exists to prove that the value should never contain '{{', or '}}'."
            );
            let id = match value.strip_prefix(Self::KEY) {
                Some(spec) => spec,
                None => continue, // not an storage id
            };
            debug_assert!(
                !id.is_empty(),
                "This exists to prove that the id should never be empty."
            );
            if storage_id.is_some() {
                panic!("storable type name contains an extra storage id segment");
            }

            storage_id = Some(Self(id.to_owned()));

            rest = &rest[end + 1..];
        }

        storage_id
    }
}
