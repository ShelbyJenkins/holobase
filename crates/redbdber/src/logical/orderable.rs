use super::*;

pub trait Orderable: Storable {
    /// Semantic description of [`cmp_view`](Self::cmp_view). Rendered into
    /// `type_name`; verified against stored tables on database open.
    const ORDER_SCHEMA: &'static OrderSchema;

    fn cmp_view(a: &Self::View<'_>, b: &Self::View<'_>) -> ::core::cmp::Ordering;
}

pub enum OrderSchema {
    /// A named native comparison: `"u64"`, `"bytes"`, `"unit"`, …
    Leaf(&'static str),
    /// Lexicographic over elements. Covers `Vec<T>` and `[T; N]` alike —
    /// their comparison semantics are identical, so their identities
    /// coincide (array lengths always match; a shorter `Vec` prefix orders
    /// first).
    Seq(&'static OrderSchema),
    /// `None < Some`, then the inner comparison.
    Optional(&'static OrderSchema),
    /// Positional lexicographic.
    Tuple(&'static [&'static OrderSchema]),
    /// Field-by-field lexicographic in the *listed* order — comparison
    /// order, which the derive sets to declaration order. Names are
    /// recorded because they are what distinguish "by `a` then `b`" from
    /// "by `b` then `a`" when the field types coincide; this is why
    /// renaming a field breaks the ordering identity.
    Fields(&'static [OrderField]),
    /// Discriminant first — declaration order, so reordering variants
    /// changes the order and therefore the identity — then the payload.
    Variants(&'static [OrderVariant]),
}

impl OrderSchema {
    /// Persistent format. Shares the storage-identity grammar, so the same
    /// injectivity argument applies: every construct is a balanced
    /// delimited group, field commas are the only depth-0 commas, and no
    /// terminal (leaf token or Rust identifier) may contain a grammar
    /// character.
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
        // No extra wrapping: `[`/`]` and `|` already delimit the variant
        // list, and every payload render is a balanced group.
        format!("{}:{}", self.name, self.schema.render())
    }
}

/// Envelope codec for the rendered order schema: `{ORDER_ID:<render>}`.
///
/// Companion to [`StorageId`]; carries no structure of its own anymore —
/// the structure lives in [`OrderSchema`], and this type only wraps its
/// render for embedding in (and extraction from) a `type_name`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrderId(String);

impl OrderId {
    pub const KEY: &'static str = "ORDER_ID:";

    /// This exists just for the debug_asserts to prove correct encoding.
    /// Braces are the only characters that can break the envelope —
    /// extraction is brace-delimited, so an inner `ORDER_ID:` substring in
    /// the payload is harmless (a field legally named `ORDER_ID` renders
    /// one). NOTE: `StorageId::new` still rejects its KEY as a substring
    /// and will fire spuriously on a field named `STORAGE_ID`; it should
    /// get this same relaxation.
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

/// Key-position counterpart to `StorableBytes`. A *separate* type on purpose:
/// `type_name` lives on `Value` and there's only one per type, so a key must
/// be a different type than the same payload used as a value to carry the
/// extra `{ORDER_ID:…}` segment.
#[doc(hidden)]
pub struct OrderableBytes<S: Orderable + ?Sized>(PhantomData<fn() -> *const S>);

impl<S: Orderable + ?Sized> core::fmt::Debug for OrderableBytes<S> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("OrderableBytes")
    }
}

impl<S: Orderable + ?Sized> ::redb::Value for OrderableBytes<S> {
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
        let storage = StorageId::new(S::storage_segment()).encoded();
        let order = OrderId::new(S::ORDER_SCHEMA.render()).encoded();
        ::redb::TypeName::new(&format!("{storage}{order}"))
    }
}

impl<S: Orderable + ?Sized> ::redb::Key for OrderableBytes<S> {
    fn compare(a: &[u8], b: &[u8]) -> ::core::cmp::Ordering {
        S::cmp_view(&S::view_or_panic(a), &S::view_or_panic(b))
    }
}

// --- native leaf impls --------------------------------------------------- //
//
// Mirrors `native.rs`: only `u64` for now; the rest of the palette follows
// the same shape as it is needed. When the byte-comparable types land
// (`str`/`String`, `[u8]`/`Vec<u8>`), they share `Leaf("bytes")`: same
// comparison, same identity.

impl Orderable for u64 {
    const ORDER_SCHEMA: &'static OrderSchema = &OrderSchema::Leaf("u64");

    fn cmp_view(a: &Self::View<'_>, b: &Self::View<'_>) -> ::core::cmp::Ordering {
        a.cmp(b)
    }
}
