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
pub struct CodecErr {
    pub phase: CodecPhase,
    pub message: String,
}

impl CodecErr {
    /// Creates a codec failure for one round-trip phase.
    pub fn new(phase: CodecPhase, message: String) -> Self {
        Self { phase, message }
    }
}

/// How one table-column root is stored, read, reconstructed, and compared.
///
/// Native roots are implemented in [`native`](super::native). The
/// `#[redbdber]` attribute emits this impl for archived user roots. The trait
/// remains deliberately unsealed; manual implementations must keep their schema,
/// codecs, and comparators consistent.
pub trait Storable: 'static {
    const SCHEMA: &'static Schema;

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

/// Archived-position capability for logical comparison.
#[doc(hidden)]
pub trait ArchivedOrd: RkyvAdmitted {
    /// Compares two archived field values.
    ///
    /// `Equal` means logical comparison equality, not archived-byte equality.
    /// Implementations must be deterministic, total, antisymmetric, and
    /// transitive.
    fn cmp_archived_field(
        left: &::rkyv::Archived<Self>,
        right: &::rkyv::Archived<Self>,
    ) -> core::cmp::Ordering;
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
/// Nested structs and enums should use `#[redbdber(admitted)]`. Manual unsafe
/// impls must audit the archived shape and admit every reachable field, element,
/// or payload type through `STRUCTURE_CHECK`.
pub unsafe trait RkyvAdmitted: ::rkyv::Archive<Archived: Sized> + Sized {
    /// Persistent logical shape.
    ///
    /// A wrong schema is a compatibility bug, not UB.
    const SCHEMA: &'static Schema;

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
        <Self as RkyvAdmitted>::SCHEMA.validate();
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
/// reachable structure declared by `T`. The controlled attributes emit this
/// gate as an eager witness and at archived root codec entry points.
pub const fn assert_admitted<T: RkyvAdmitted>() {
    let () = <T as RkyvAdmissionGate>::CHECK;
}

/// Checks that a derived archived struct has the expected inline layout.
///
/// The controlled macro passes the sum of the archived field sizes. The check
/// assumes its generated align-one archived struct has no hidden fields or
/// padding and fails closed if rustc or rkyv changes that assumption. It is a
/// canary for inline layout, not proof of the out-of-line archived graph. This
/// check is for structs, not enums.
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
/// Its redb type name contains one [`SchemaId`] for every column role. Payload
/// markers and non-default ordering metadata participate in that identity,
/// while payload values remain ordinary encoded record data and are skipped
/// only by generated comparison.
///
/// This wrapper exists because a `Storable` type cannot implement
/// `redb::Value` directly (foreign trait, bare type parameter — orphan rule;
/// and redb already implements `Value` for the native types). It also keeps
/// redb's infallible, eager `from_bytes` a no-op so that all real decoding
/// happens in the logical layer, where errors have somewhere to go.
pub(crate) struct ValueBytes<S: Storable + ?Sized>(PhantomData<fn() -> *const S>);

impl<S: Storable + ?Sized> ValueBytes<S> {
    pub(crate) fn encode<'a>(value: &'a S::Input) -> Result<S::Bytes<'a>, CodecErr> {
        let bytes = S::bytes(value)?;

        if let Some(expected_width) = S::fixed_width() {
            let actual_width = bytes.as_ref().len();
            if actual_width != expected_width {
                return Err(CodecErr::new(
                    CodecPhase::Bytes,
                    format!(
                        "encoded byte length {actual_width} does not match fixed width \
                         {expected_width}"
                    ),
                ));
            }
        }

        Ok(bytes)
    }
}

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
        S::SCHEMA.validate();
        ::redb::TypeName::new(&SchemaId::new(S::SCHEMA.render()).encoded())
    }
}

impl<S: Storable + ?Sized> ::redb::Key for ValueBytes<S> {
    fn compare(left: &[u8], right: &[u8]) -> ::core::cmp::Ordering {
        // redb can supply disk-derived bytes and its comparator has no error
        // channel, so both roots are fully validated before comparison.
        S::cmp_view(&S::view_or_panic(left), &S::view_or_panic(right))
    }
}

/// A malformed redb type-name envelope.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum SchemaIdParseErr {
    #[error("type name contains no ID envelope")]
    Empty,
    #[error("type name contains data before its ID envelope")]
    MissingOpeningBrace,
    #[error("type name has an unclosed ID envelope or trailing data")]
    MissingClosingBrace,
    #[error("type name contains nested or repeated ID envelopes")]
    NestedOrRepeatedEnvelope,
    #[error("type name ID envelope has no ':' delimiter")]
    MissingDelimiter,
    #[error("type name ID envelope has an empty key")]
    EmptyKey,
    #[error("type name ID envelope has an empty payload")]
    EmptyPayload,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemaId(String);

impl SchemaId {
    pub const KEY: &'static str = "SCHEMA_ID:";

    /// Constructs an ID from a rendered logical schema.
    ///
    /// Empty payloads are not identities, and braces are reserved for framing.
    #[track_caller]
    pub fn new(id: String) -> Self {
        assert!(
            !id.is_empty() && !id.contains('{') && !id.contains('}'),
            "schema id payload must be non-empty and must not contain '{{' or '}}'"
        );
        Self(id)
    }

    pub fn encoded(&self) -> String {
        let encoded = format!("{{{}{}}}", Self::KEY, &self.0);

        debug_assert_eq!(
            Self::try_from_encoded(&encoded),
            Ok(Some(self.clone())),
            "freshly encoded schema id must round-trip through the canonical envelope parser"
        );

        encoded
    }

    /// Extracts a [`SchemaId`] from one canonical identity envelope.
    ///
    /// A syntactically valid envelope with another key returns `None`. Empty or
    /// malformed input, surrounding data, nested braces, and additional
    /// segments return a parse error.
    pub fn try_from_encoded(type_name: &str) -> Result<Option<Self>, SchemaIdParseErr> {
        if type_name.is_empty() {
            return Err(SchemaIdParseErr::Empty);
        }

        let Some(segment) = type_name.strip_prefix('{') else {
            return Err(SchemaIdParseErr::MissingOpeningBrace);
        };
        let Some(segment) = segment.strip_suffix('}') else {
            return Err(SchemaIdParseErr::MissingClosingBrace);
        };
        if segment.contains('{') || segment.contains('}') {
            return Err(SchemaIdParseErr::NestedOrRepeatedEnvelope);
        }

        let Some((key, payload)) = segment.split_once(':') else {
            return Err(SchemaIdParseErr::MissingDelimiter);
        };
        if key.is_empty() {
            return Err(SchemaIdParseErr::EmptyKey);
        }
        if payload.is_empty() {
            return Err(SchemaIdParseErr::EmptyPayload);
        }

        if key != Self::KEY.trim_end_matches(':') {
            return Ok(None);
        }

        Ok(Some(Self(payload.to_owned())))
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    struct InvalidSchema;

    impl Storable for InvalidSchema {
        const SCHEMA: &'static Schema = &Schema::Leaf("box(u8)");

        type Input = ();
        type Owned = ();
        type View<'a> = ();
        type Bytes<'a> = &'a [u8];

        fn cmp_view(_: &Self::View<'_>, _: &Self::View<'_>) -> core::cmp::Ordering {
            core::cmp::Ordering::Equal
        }

        fn bytes(_: &Self::Input) -> Result<Self::Bytes<'_>, CodecErr> {
            Ok(&[])
        }

        fn view(_: &[u8]) -> Result<Self::View<'_>, CodecErr> {
            Ok(())
        }

        fn to_owned(_: Self::View<'_>) -> Result<Self::Owned, CodecErr> {
            Ok(())
        }
    }

    struct WrongWidth;

    impl Storable for WrongWidth {
        const SCHEMA: &'static Schema = &Schema::Leaf("wrong_width_fixture");

        type Input = ();
        type Owned = ();
        type View<'a> = ();
        type Bytes<'a> = &'a [u8];

        fn cmp_view(_: &Self::View<'_>, _: &Self::View<'_>) -> core::cmp::Ordering {
            core::cmp::Ordering::Equal
        }

        fn fixed_width() -> Option<usize> {
            Some(1)
        }

        fn bytes(_: &Self::Input) -> Result<Self::Bytes<'_>, CodecErr> {
            Ok(&[0, 1])
        }

        fn view(_: &[u8]) -> Result<Self::View<'_>, CodecErr> {
            Ok(())
        }

        fn to_owned(_: Self::View<'_>) -> Result<Self::Owned, CodecErr> {
            Ok(())
        }
    }

    #[test]
    fn manual_invalid_schema_cannot_reach_a_redb_type_name() {
        assert!(
            std::panic::catch_unwind(|| {
                <ValueBytes<InvalidSchema> as ::redb::Value>::type_name()
            })
            .is_err()
        );
    }

    #[test]
    fn adapter_rejects_a_manual_fixed_width_mismatch() {
        let error = ValueBytes::<WrongWidth>::encode(&()).unwrap_err();

        assert_eq!(error.phase, CodecPhase::Bytes);
        assert_eq!(
            error.message,
            "encoded byte length 2 does not match fixed width 1"
        );
    }
}
