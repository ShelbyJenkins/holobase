//! Admission for the direct redb-backed rkyv path.
//!
//! [`Storable`](super::Storable) says how a *root* is stored. Admission
//! answers a different question about *every* type reachable from that root
//! through the archived graph: does its archived form need only byte
//! alignment? Roots and reachable types are different sets, so this lives on
//! its own marker rather than on `Storable` — a nested type like `String`
//! already has a native `Storable` meaning that has nothing to do with its
//! archived shape.a
//!
//! The division of responsibility:
//!
//! - **This module** owns the marker, the compile-time checks, and the
//!   audited floor of foreign types.
//! - **`#[derive(RkyvAdmitted)]`** (from `redbdber-derive`) owns the one
//!   thing ordinary code cannot do: reading a struct or enum and listing its
//!   field and variant payload types, so those types can be required to be
//!   members. It emits the membership impl (with one bound per field), the
//!   eager root witness, and the size-sum cross-check.

use super::*;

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
    const STORAGE_SCHEMA: &'static StorageSchema;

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

/// Marks a type as safe for the direct redb-backed rkyv path.
///
/// # Safety
///
/// An impl promises that `Archived<Self>` and everything reachable from it can
/// be read from byte-aligned storage under this crate's pinned rkyv config.
///
/// `assert_admitted::<T>()` is the compile-time gate. Call it in a `const`
/// context anywhere `T` is accepted into this path. It checks the archived root
/// alignment, then evaluates `T::STRUCTURE_CHECK`.
///
/// Derived structs and enums should use `#[derive(RkyvAdmitted)]`. Manual impls
/// must audit the archived shape and admit every reachable field, element, or
/// payload type through `STRUCTURE_CHECK`.
pub unsafe trait RkyvAdmitted: ::rkyv::Archive<Archived: Sized> + Sized {
    /// Persistent storage shape.
    ///
    /// A wrong schema is a compatibility bug, not UB.
    const SCHEMA: &'static StorageSchema;

    /// Admits the types reachable from this type's archived form.
    ///
    /// Derived types use this to check fields and variant payloads. Containers
    /// use it to check element types. Leaf types usually use `()`.
    ///
    /// Do not check `Self` here; `assert_admitted::<Self>()` does that.
    const STRUCTURE_CHECK: ();
}

trait RkyvAdmissionGate: RkyvAdmitted {
    const CHECK: () = {
        let archived_align = ::core::mem::align_of::<::rkyv::Archived<Self>>();

        ::const_panic::concat_assert!(
            archived_align == 1,
            "\ntype is not admissible on the direct redb rkyv path",
            "\nrequired alignment: 1",
            "\narchived alignment: ",
            archived_align,
        );
        let () = <Self as RkyvAdmitted>::STRUCTURE_CHECK;
    };
}

impl<T: RkyvAdmitted> RkyvAdmissionGate for T {}

/// Compile-time gate for the direct rkyv path.
///
/// Checks that `Archived<T>` needs only byte alignment, then checks the
/// reachable structure declared by `T`.
/// in rkyv-generated Storable impls `bytes` and `view` call:
///     const {
///        assert_admitted::<Self>();
///    }
pub const fn assert_admitted<T: RkyvAdmitted>() {
    let () = <T as RkyvAdmissionGate>::CHECK;
}

/// Checks that a derived archived struct has the expected inline layout.
///
/// The derive passes the sum of the archived field sizes. A mismatch means the
/// derived field list no longer matches the archived struct layout. This check
/// is for structs, not enums.
pub const fn assert_archived_size_sum<T: RkyvAdmitted>(field_size_sum: usize) {
    let archived_size = ::core::mem::size_of::<::rkyv::Archived<T>>();
    ::const_panic::concat_assert!(
        archived_size == field_size_sum,
        "\narchived struct layout does not match its declared fields",
        "\narchived size: ",
        archived_size,
        "\nsum of archived field sizes: ",
        field_size_sum,
    );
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
pub struct ValueBytes<S: Storable + ?Sized>(PhantomData<fn() -> *const S>);

impl<S: Storable + ?Sized> core::fmt::Debug for ValueBytes<S> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("ValueBytes")
    }
}

impl<S: Storable + ?Sized> ::redb::Value for ValueBytes<S> {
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
        ::redb::TypeName::new(&StorageId::new(S::STORAGE_SCHEMA.render()).encoded())
    }
}

pub enum StorageSchema {
    /// A nominal root wrapper. It reuses the inner codec and byte layout while
    /// keeping a distinct storage identity under the wrapper's declared name.
    Newtype(&'static str, &'static StorageSchema),
    Leaf(&'static str),
    List(&'static StorageSchema),
    Optional(&'static StorageSchema),
    Array(u64, &'static StorageSchema),
    Tuple(&'static [&'static StorageSchema]),
    Fields(&'static [StorageField]),
    Variants(&'static [StorageVariant]),
}

impl StorageSchema {
    pub fn render(&self) -> String {
        match self {
            StorageSchema::Newtype(name, inner) => {
                format!("!{name}({})", inner.render())
            }
            StorageSchema::Leaf(tok) => tok.to_string(),
            StorageSchema::List(inner) => format!("({})", inner.render()),
            StorageSchema::Optional(inner) => format!("?({})", inner.render()),
            StorageSchema::Array(n, inner) => format!("({};{})", inner.render(), n),
            StorageSchema::Tuple(elems) => {
                let inner = elems
                    .iter()
                    .map(|e| e.render())
                    .collect::<Vec<_>>()
                    .join(",");
                if elems.len() == 1 {
                    format!("({inner},)")
                } else {
                    format!("({inner})")
                }
            }
            StorageSchema::Fields(fields) => fields
                .iter()
                .map(|f| f.render())
                .collect::<Vec<_>>()
                .join(","),
            StorageSchema::Variants(variants) => format!(
                "[{}]",
                variants
                    .iter()
                    .map(|v| v.render())
                    .collect::<Vec<_>>()
                    .join("|")
            ),
        }
    }
}

pub struct StorageField {
    pub name: &'static str,
    pub schema: &'static StorageSchema,
}

impl StorageField {
    pub fn render(&self) -> String {
        format!("({}:{})", self.name, self.schema.render())
    }
}

pub struct StorageVariant {
    pub name: &'static str,
    /// Payload shape. The derive maps unit variants to `&Schema::Leaf("unit")`,
    /// tuple variants to `Schema::Tuple`, and struct variants to `Schema::Struct`.
    pub schema: &'static StorageSchema,
}

impl StorageVariant {
    pub fn render(&self) -> String {
        format!("{}:{}", self.name, self.schema.render())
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
