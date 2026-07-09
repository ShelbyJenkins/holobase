//! Ordering for the key position: redb's `Key` on top of [`Storable`].
//!
//! In redb, comparator equality *is* identity, so a key's ordering identity
//! must pin its comparison *semantics* and any change must be detected. That
//! identity is [`OrderSchema`], rendered once into the `{ORDER_ID:…}` segment
//! of the table's `type_name` and checked on database open.
//!
//! # Three traits — the ordering shadow of the storage traits
//!
//! Ordering mirrors the storage split one-for-one. Storage has an identity
//! (`SCHEMA`), a root operation ([`Storable`]: bytes/view/`type_name`), and a
//! reachable-position operation ([`RkyvAdmitted`]: the align-1 promise).
//! Ordering has the same three:
//!
//! - [`Orderable`] — **public**. The ordering identity, and only that:
//!   `const ORDER_SCHEMA`. Its supertrait is `'static`, not `Storable`, so a
//!   field-only type (tuple, `Option<T>`, `[T; N]`) can carry an identity
//!   without being a root key. Mirrors the storage `SCHEMA`.
//! - [`RootOrderable`] — **hidden**. How redb compares a *root* key, over
//!   [`Storable::View`]. This is why native keys work: a `u64` root is a
//!   decoded scalar (`cmp_view`), not archived bytes. Mirrors [`Storable`].
//! - [`ArchivedFieldOrd`] — **hidden**. How to compare a value in *archived
//!   field position*, over `Archived<Self>`. It is the recursion a composite
//!   walks; it carries no schema, reusing `Orderable::ORDER_SCHEMA` through
//!   the supertrait bound. Mirrors [`RkyvAdmitted`].
//!
//! The root/field split is real, not ceremony: the same `u64` is a decoded
//! scalar as a root (`cmp_view`) and archived bytes as a field
//! (`cmp_archived_field`). Two contexts, two signatures.
//!
//! # Leaves are declared by macro, not a trait
//!
//! A leaf's schema is fully determined by one token string, so leaves are
//! declared with [`order_leaf!`] — the ordering-side twin of `admit_leaf!`.
//! One invocation emits both a leaf's identity (`Orderable` as `Leaf(token)`)
//! and its archived comparison (`ArchivedFieldOrd`); no leaf hand-authors an
//! [`OrderSchema`] tree. Only *non-leaf* types carry a real schema:
//! containers through the generic floor below, user types through
//! `#[derive(Orderable)]`. This keeps "a schema is defined only for non-leaf
//! types" literally true while staying a macro — exactly how storage handles
//! its own leaves, and with no blanket impl or coherence reasoning to carry.
//!
//! # Derive discharges the claim
//!
//! `#[derive(Orderable)]` walks the fields once and emits all three impls:
//! `ORDER_SCHEMA` (the identity), `cmp_archived_field` (the recursion), and
//! the `RootOrderable` shim. Co-emission from one walk is the drift
//! guarantee — schema and comparison cannot disagree because neither exists
//! without the other. A hand-written impl is a hand audit of that agreement.
//!
//! The rendered format is persistent: once anything is stored, these strings
//! *are* the algorithm. The golden tests at the bottom make any render change
//! a red test rather than a silent migration.

use super::*;

/// The ordering identity of a type — nothing else.
///
/// Supertrait is `'static`, *not* `Storable`: a type that only ever appears
/// as a field (a tuple, `Option<T>`, an array) needs an identity but is not a
/// root key, and must not be forced to implement the whole storage surface.
pub trait Orderable: 'static {
    /// Semantic description of this type's comparison. For a composite this
    /// is `Fields`/`Variants`/`Tuple`; for a leaf it is `Leaf(token)`, emitted
    /// by [`order_leaf!`]. Rendered into `type_name` and verified on database
    /// open.
    const ORDER_SCHEMA: &'static OrderSchema;
}

/// Comparison in *archived field position*: the recursive counterpart to
/// [`Orderable`]. Reachable inside some root's archived graph, so it requires
/// [`RkyvAdmitted`]; it carries **no** schema — the schema lives on
/// [`Orderable`], reached through the supertrait bound.
///
/// A leaf comparison used in key position must return `Equal` only when the
/// archived encodings are identical (redb deduplicates keys that compare
/// `Equal`), which rules out non-injective leaf semantics such as
/// case-insensitive string comparison.
pub trait ArchivedFieldOrd: Orderable + RkyvAdmitted + ::rkyv::Archive
where
    ::rkyv::Archived<Self>: Sized,
{
    fn cmp_archived_field(
        a: &::rkyv::Archived<Self>,
        b: &::rkyv::Archived<Self>,
    ) -> ::core::cmp::Ordering;
}

/// How redb compares a *root* key, over [`Storable::View`]. Bundles the three
/// things a root needs: it is [`Storable`] (bytes/views), it has an identity
/// ([`Orderable`]), and it knows how to compare views. For a rkyv root,
/// `cmp_view` delegates to [`ArchivedFieldOrd::cmp_archived_field`]; for a
/// native root (e.g. `u64`) it compares decoded scalars directly.
///
/// This trait — not raw archived access — is what keeps a *key*'s byte format
/// as abstract as a *value*'s: routing `Key::compare` through `Storable::View`
/// is why native keys, whose bytes are not `Archived<Self>`, compare
/// correctly.
pub trait RootOrderable: Storable + Orderable {
    fn cmp_view(a: &Self::View<'_>, b: &Self::View<'_>) -> ::core::cmp::Ordering;
}

/// Key-position counterpart to `StorableBytes`. A *separate* type on purpose:
/// `type_name` lives on `Value` and there's only one per type, so a key must
/// be a different type than the same payload used as a value to carry the
/// extra `{ORDER_ID:…}` segment.
#[doc(hidden)]
pub struct OrderableBytes<S: RootOrderable + ?Sized>(PhantomData<fn() -> *const S>);

impl<S: RootOrderable + ?Sized> core::fmt::Debug for OrderableBytes<S> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("OrderableBytes")
    }
}

impl<S: RootOrderable + ?Sized> ::redb::Value for OrderableBytes<S> {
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
        let storage = StorageId::new(S::STORAGE_SCHEMA.render()).encoded();
        let order = OrderId::new(S::ORDER_SCHEMA.render()).encoded();
        ::redb::TypeName::new(&format!("{storage}{order}"))
    }
}

impl<S: RootOrderable + ?Sized> ::redb::Key for OrderableBytes<S> {
    fn compare(a: &[u8], b: &[u8]) -> ::core::cmp::Ordering {
        S::cmp_view(&S::view_or_panic(a), &S::view_or_panic(b))
    }
}

/// Declarative comparison semantics. Shares the storage-identity grammar.
///
/// The leaf vocabulary is where comparison *policy* lives, and it is
/// deliberately distinct from the storage tokens: `String` and `Vec<u8>`
/// share `Leaf("bytes")` (same raw-byte comparison, different storage
/// identities), and a float leaf pins NaN policy (`"f64.total"`).
pub enum OrderSchema {
    /// A named native comparison: `"u64"`, `"bytes"`, `"unit"`, …
    Leaf(&'static str),
    /// Lexicographic over elements. Covers `Vec<T>` and `[T; N]` alike —
    /// identical comparison semantics, hence identical identities (array
    /// lengths always match; a shorter `Vec` prefix orders first).
    Seq(&'static OrderSchema),
    /// `None < Some`, then the inner comparison.
    Optional(&'static OrderSchema),
    /// Positional lexicographic.
    Tuple(&'static [&'static OrderSchema]),
    /// Field-by-field lexicographic in the *listed* order. Names are recorded
    /// because they distinguish "by `a` then `b`" from "by `b` then `a`"
    /// when field types coincide; renaming a field changes the identity.
    Fields(&'static [OrderField]),
    /// Discriminant first — declaration order, so reordering variants changes
    /// both the order and the identity — then the payload.
    Variants(&'static [OrderVariant]),
}

impl OrderSchema {
    /// Persistent format. Every construct is a balanced delimited group,
    /// field commas are the only depth-0 commas, and no terminal (leaf token
    /// or Rust identifier) may contain a grammar character — so no construct
    /// can forge another's delimiters.
    pub fn render(&self) -> String {
        match self {
            OrderSchema::Leaf(tok) => tok.to_string(),
            OrderSchema::Seq(inner) => format!("({})", inner.render()),
            OrderSchema::Optional(inner) => format!("?({})", inner.render()),
            OrderSchema::Tuple(elems) => {
                let inner = elems
                    .iter()
                    .map(|e| e.render())
                    .collect::<Vec<_>>()
                    .join(",");
                // `(x,)` — the trailing comma keeps a 1-tuple distinct from
                // `Seq`'s `(x)`.
                if elems.len() == 1 {
                    format!("({inner},)")
                } else {
                    format!("({inner})")
                }
            }
            OrderSchema::Fields(fields) => fields
                .iter()
                .map(|f| f.render())
                .collect::<Vec<_>>()
                .join(","),
            OrderSchema::Variants(variants) => format!(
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

pub struct OrderField {
    pub name: &'static str,
    pub schema: &'static OrderSchema,
}

impl OrderField {
    pub fn render(&self) -> String {
        format!("({}:{})", self.name, self.schema.render())
    }
}

pub struct OrderVariant {
    pub name: &'static str,
    /// Payload comparison. The derive maps unit variants to
    /// `&OrderSchema::Leaf("unit")`, tuple variants to `Tuple`, and struct
    /// variants to `Fields`.
    pub schema: &'static OrderSchema,
}

impl OrderVariant {
    pub fn render(&self) -> String {
        // No extra wrapping: `[`/`]` and `|` already delimit the list, and
        // every payload render is a balanced group.
        format!("{}:{}", self.name, self.schema.render())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrderId(String);

impl OrderId {
    pub const KEY: &'static str = "ORDER_ID:";

    /// This exists just for the debug_asserts to prove correct encoding.
    /// Braces are the only characters that can break the envelope —
    /// extraction is brace-delimited, so an inner `ORDER_ID:` substring in
    /// the payload is harmless (a field legally named `ORDER_ID` renders
    /// one). NOTE: `StorageId::new` still rejects its KEY as a substring and
    /// will fire spuriously on a field named `STORAGE_ID`; it should get this
    /// same relaxation.
    pub fn new(id: String) -> Self {
        debug_assert!(
            !id.is_empty() && !id.contains('{') && !id.contains('}'),
            "This exists to prove that the id should never be empty or contain '{{' or '}}'."
        );
        Self(id)
    }

    pub fn encoded(&self) -> String {
        format!("{{{}{}}}", Self::KEY, &self.0)
    }

    /// Extracts an `OrderId` from a type name string, returning `None` if no
    /// order id is present. Panics if the type name is malformed or contains
    /// multiple order ids.
    pub fn try_from_encoded(type_name: &str) -> Option<Self> {
        debug_assert!(
            !type_name.is_empty() && type_name.contains('{') && type_name.contains('}'),
            "This exists to prove that the type name should never be empty and that it must contain '{{', or '}}'."
        );

        let mut order_id = None;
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
                None => continue, // not an order id
            };
            debug_assert!(
                !id.is_empty(),
                "This exists to prove that the id should never be empty."
            );
            if order_id.is_some() {
                panic!("storable type name contains an extra order id segment");
            }

            order_id = Some(Self(id.to_owned()));

            rest = &rest[end + 1..];
        }

        order_id
    }
}
