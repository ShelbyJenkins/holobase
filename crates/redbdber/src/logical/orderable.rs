//! Ordering for the key position: redb's `Key` on top of [`Storable`].
//!
//! In redb, comparator equality is key identity, so a key's persistent ordering
//! identity must pin its comparison semantics. [`Orderable::ORDER_SCHEMA`]
//! declares that identity, while archived comparison executes the same declared
//! ordering directly.
//!
//! `STORAGE_ID` encodes exactly what is stored. `ORDER_ID` encodes exactly what
//! is compared. They intentionally diverge when stored fields are excluded with
//! `payload` or when comparison order differs from declaration order. Persistent
//! compatibility requires both identities.
//!
//! # Roles
//!
//! [`Orderable`] declares persistent recursive comparison identity.
//! [`ArchivedOrd`] compares values in archived field position. [`KeyOrd`]
//! adapts a root [`Storable::View`] to the same order.
//!
//! Archived comparison is recursive and short-circuiting. Native roots such as
//! `u64` may compare decoded root views rather than archived representations.
//! Root and archived comparison must still define the same logical order.
//!
//! A key newtype delegates `ORDER_SCHEMA` and root comparison to its inner
//! key. Its wrapper name is absent from `ORDER_ID` because it does not alter
//! what is compared; nominal distinction comes from the wrapper `STORAGE_ID`.
//! Newtype mode is root-only and does not generate an archived wrapper or an
//! [`ArchivedOrd`] implementation.
//!
//! # Projection equality
//!
//! A key's ordering projection consists of its participating fields in resolved
//! comparison order, including nested comparison rules, descending direction,
//! and enum rank. Two stored values are projection-equal when comparison of that
//! projection returns [`core::cmp::Ordering::Equal`], even if their complete
//! encodings differ. They are then one logical ordinary-table key or multimap
//! member.
//!
//! A payload field remains in `STORAGE_ID` but is absent from `ORDER_ID`. A
//! comparison permutation leaves declaration order in `STORAGE_ID` while
//! `ORDER_ID` records resolved comparison order. This divergence is the intended
//! separation between stored representation and logical ordered identity.
//!
//! Payload fields are primarily useful for multimap members. A multimap member
//! has no separate value column, so payload stores data alongside the member
//! without including that data in member identity. For ordinary tables,
//! non-identifying data should normally live in the value column. Which
//! ordering-equal key encoding remains stored is unspecified, so key payload
//! read-back is indeterminate and is not an update channel. Multimap member
//! payload is effectively write-once; updating it requires removing the logical
//! member and inserting the replacement, preferably in one write transaction.
//!
//! Projection equality depends on redb resolving ordered equality through the
//! comparator even when the stored bytes differ, without a byte-equality
//! requirement or byte-inequality shortcut. This is an empirical redb property
//! pinned by the ordinary-table and multimap integration tests and is therefore
//! coupled to the selected redb version. A redb dependency upgrade must retain
//! and pass the unequal-bytes/comparator-equal integration tests before it is
//! accepted.
//!
//! # Persistent grammar
//!
//! A leaf is its project-owned token. A sequence is `(inner)`, an optional is
//! `?(inner)`, and one complete descending child is `~(inner)`. Complete
//! positional groups render as `(a,b)` or `(a,)`. Reordered or projected
//! positional groups retain original declaration indices, such as `(1:a,0:b)`
//! or `(2:a,)`. Named fields render as `<(name:schema),...>` and variants as
//! `[Name:payload|...]`.
//!
//! The empty forms remain distinct: `<>` is an empty named shape, `()` is an
//! empty positional shape, `[]` is an empty enum, and `unit` is a unit leaf.
//!
//! `ORDER_SCHEMA` is compatibility-sensitive persistent identity. Changing its
//! render is an ordering migration even when storage layout is unchanged.
//! `#[redbdber::key]` is the documented implementation path. Manual ordering
//! implementations are unsupported compatibility-sensitive internals.

use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[doc(hidden)]
pub enum OrderSchema {
    Leaf(&'static str),
    Seq(&'static OrderSchema),
    Optional(&'static OrderSchema),
    Tuple(&'static [&'static OrderSchema]),
    IndexedTuple(&'static [OrderTupleField]),
    Fields(&'static [OrderField]),
    Variants(&'static [OrderVariant]),
    Desc(&'static OrderSchema),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[doc(hidden)]
pub struct OrderTupleField {
    pub index: usize,
    pub schema: &'static OrderSchema,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[doc(hidden)]
pub struct OrderField {
    pub name: &'static str,
    pub schema: &'static OrderSchema,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[doc(hidden)]
pub struct OrderVariant {
    pub name: &'static str,
    pub schema: &'static OrderSchema,
}

impl OrderSchema {
    pub fn render(&self) -> String {
        match self {
            Self::Leaf(token) => (*token).to_owned(),
            Self::Seq(inner) => format!("({})", inner.render()),
            Self::Optional(inner) => format!("?({})", inner.render()),
            Self::Tuple(elements) => {
                let inner = elements
                    .iter()
                    .map(|element| element.render())
                    .collect::<Vec<_>>()
                    .join(",");

                if elements.len() == 1 {
                    format!("({inner},)")
                } else {
                    format!("({inner})")
                }
            }
            Self::IndexedTuple(fields) => {
                let inner = fields
                    .iter()
                    .map(|field| format!("{}:{}", field.index, field.schema.render()))
                    .collect::<Vec<_>>()
                    .join(",");

                if fields.len() == 1 {
                    format!("({inner},)")
                } else {
                    format!("({inner})")
                }
            }
            Self::Fields(fields) => format!(
                "<{}>",
                fields
                    .iter()
                    .map(|field| format!("({}:{})", field.name, field.schema.render()))
                    .collect::<Vec<_>>()
                    .join(",")
            ),
            Self::Variants(variants) => format!(
                "[{}]",
                variants
                    .iter()
                    .map(|variant| format!("{}:{}", variant.name, variant.schema.render()))
                    .collect::<Vec<_>>()
                    .join("|")
            ),
            Self::Desc(inner) => format!("~({})", inner.render()),
        }
    }
}

/// The ordering declaration for a key-position type.
///
/// `ORDER_SCHEMA` describes exactly the recursively compared projection,
/// including participating children, their resolved precedence and direction,
/// and enum rank. It excludes payload fields. Its render is the
/// compatibility-sensitive persistent comparison identity. Implementations are
/// generated by `#[redbdber::key]` or supplied by the audited native ordering
/// floor.
pub trait Orderable: 'static {
    const ORDER_SCHEMA: &'static OrderSchema;
}

/// Archived-position capability for logical key comparison.
#[doc(hidden)]
pub trait ArchivedOrd: Orderable + RkyvAdmitted {
    /// Compares the declared ordering projection of two archived values.
    ///
    /// All fields participate by default. A key declaration may deliberately
    /// exclude payload fields from comparison. `Equal` means projection
    /// equality, not archived-byte equality, so values that differ only in
    /// payload fields are the same logical redb key or multimap member.
    ///
    /// Implementations must be deterministic, total, antisymmetric, and
    /// transitive. A root [`KeyOrd`] implementation must agree with this
    /// archived comparison.
    fn cmp_archived_field(
        left: &::rkyv::Archived<Self>,
        right: &::rkyv::Archived<Self>,
    ) -> core::cmp::Ordering;
}

/// Hidden adapter used by redb when a type occupies the root key position.
///
/// Routing comparison through [`Storable::View`] keeps native root byte formats
/// abstract: a native `u64` root compares decoded scalars, while an archived
/// user key delegates to direct archived comparison.
#[doc(hidden)]
pub trait KeyOrd: Storable + Orderable {
    fn cmp_view(a: &Self::View<'_>, b: &Self::View<'_>) -> ::core::cmp::Ordering;
}

/// Key-position counterpart to `ValueBytes`.
///
/// Its redb type name concatenates the complete storage identity with the
/// complete comparison identity. A separate type is required because redb
/// exposes one `Value::type_name` per Rust type, while a key requires both.
#[doc(hidden)]
pub struct KeyBytes<S: KeyOrd + ?Sized>(PhantomData<fn() -> *const S>);

impl<S: KeyOrd + ?Sized> core::fmt::Debug for KeyBytes<S> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("KeyBytes")
    }
}

impl<S: KeyOrd + ?Sized> ::redb::Value for KeyBytes<S> {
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

    fn from_bytes<'a>(data: &'a [u8]) -> &'a [u8]
    where
        Self: 'a,
    {
        data
    }

    fn as_bytes<'a, 'b: 'a>(v: &'a &'b [u8]) -> &'a [u8]
    where
        Self: 'b,
    {
        *v
    }

    fn type_name() -> ::redb::TypeName {
        let storage = StorageId::new(S::STORAGE_SCHEMA.render());
        let order = OrderId::new(S::ORDER_SCHEMA.render());
        let encoded = format!("{}{}", storage.encoded(), order.encoded());

        #[cfg(debug_assertions)]
        {
            let parsed_storage = StorageId::try_from_encoded(&encoded);
            let parsed_order = OrderId::try_from_encoded(&encoded);

            debug_assert_eq!(
                parsed_storage.as_ref(),
                Some(&storage),
                "key type name must preserve the exact storage identity segment"
            );
            debug_assert_eq!(
                parsed_order.as_ref(),
                Some(&order),
                "key type name must preserve the exact ordering identity segment"
            );
        }

        ::redb::TypeName::new(&encoded)
    }
}

impl<S: KeyOrd + ?Sized> ::redb::Key for KeyBytes<S> {
    fn compare(a: &[u8], b: &[u8]) -> ::core::cmp::Ordering {
        S::cmp_view(&S::view_or_panic(a), &S::view_or_panic(b))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrderId(String);

impl OrderId {
    pub const KEY: &'static str = "ORDER_ID:";

    /// Constructs an ID from a rendered ordering schema.
    ///
    /// The payload may contain `ORDER_ID:` because braces, not key text,
    /// delimit the envelope. Empty payloads are not identities, and braces are
    /// reserved for framing; either condition panics.
    #[track_caller]
    pub fn new(id: String) -> Self {
        assert!(
            !id.is_empty() && !id.contains('{') && !id.contains('}'),
            "order id payload must be non-empty and must not contain '{{' or '}}'"
        );
        Self(id)
    }

    pub fn encoded(&self) -> String {
        let encoded = format!("{{{}{}}}", Self::KEY, &self.0);

        debug_assert_eq!(
            super::storable::StorageId::extract_id_segment(&encoded, Self::KEY),
            Some(self.0.as_str()),
            "freshly encoded order id must round-trip through the shared id-envelope parser"
        );

        encoded
    }

    /// Extracts an `OrderId` from a trusted RedbDber type name.
    ///
    /// The input must consist entirely of one or more `{KEY:payload}` segments
    /// with non-empty keys and payloads. A well-formed type name with no order
    /// segment returns `None`. Malformed framing or more than one order segment
    /// is an internal or on-disk invariant violation and intentionally panics
    /// rather than producing a recoverable parse error.
    #[track_caller]
    pub fn try_from_encoded(type_name: &str) -> Option<Self> {
        super::storable::StorageId::extract_id_segment(type_name, Self::KEY)
            .map(|id| Self::new(id.to_owned()))
    }
}
