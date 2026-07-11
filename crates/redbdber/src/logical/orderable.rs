//! Ordering for the key position: redb's `Key` on top of [`Storable`].
//!
//! In redb, comparator equality *is* identity, so a key's ordering identity
//! must pin its comparison *semantics* and any change must be detected. That
//! identity is [`OrderSchema`], rendered once into the `{ORDER_ID:…}` segment
//! of the table's `type_name` and checked on database open.
//!
//! # Three traits — the ordering shadow of storage
//!
//! Storage separates persistent identity (`RkyvAdmitted::SCHEMA`), root
//! encoding and decoding ([`Storable`]), and archived-field admission
//! ([`RkyvAdmitted`]). [`ValueBytes`] publishes the storage identity through
//! redb's `type_name`. Ordering mirrors the same split:
//!
//! - [`Orderable`] is the ordering identity, and only that: `ORDER_SCHEMA`.
//!   Its supertrait is `'static`, not `Storable`, so a field-only type such as
//!   a tuple, `Option<T>`, or `[T; N]` can carry identity without being a root
//!   key.
//! - [`KeyOrd`] compares a root key through [`Storable::View`]. A native `u64`
//!   root is therefore a decoded scalar rather than archived bytes.
//! - [`ArchivedOrd`] compares values in archived field position. It is the
//!   recursion walked by composites and reuses `Orderable::ORDER_SCHEMA`
//!   through its supertrait.
//!
//! [`KeyBytes`] combines storage and ordering identities in redb's `type_name`.
//! The root/field split is real: the same `u64` is a decoded scalar as a root
//! (`cmp_view`) and archived bytes as a field (`cmp_archived_field`).
//!
//! # Native leaf declarations
//!
//! Native identities and comparisons live in [`native`](super::native).
//! `native_scalar_storage!` emits the repetitive scalar storage and admission
//! impls, and `native_scalar_order!` adds ordering for the orderable scalar
//! subset. Special cases such as `String`, `bool`, `char`, and `()` use explicit
//! impls; containers use generic impls.
//!
//! # The key attribute discharges the claim
//!
//! `#[redbdber::key]` walks a user type once and emits the three ordering impls:
//! `Orderable` for identity, `ArchivedOrd` for recursive field comparison, and
//! the `KeyOrd` root shim. Co-emission from one walk prevents the schema and
//! comparison from drifting apart. A hand-written implementation requires the
//! same agreement to be audited manually.
//!

use super::*;

/// The ordering identity of a type — nothing else.
///
/// Supertrait is `'static`, *not* `Storable`: a type that only ever appears
/// as a field (a tuple, `Option<T>`, an array) needs an identity but is not a
/// root key, and must not be forced to implement the whole storage surface.
pub trait Orderable: 'static {
    /// Semantic description of this type's comparison. For a composite this
    /// is `Fields`/`Variants`/`Tuple`; native leaf declarations in
    /// [`native`](super::native) use `Leaf(token)`. The schema is rendered into
    /// `type_name` and verified on database open.
    const ORDER_SCHEMA: &'static OrderSchema;
}

/// How redb compares a *root* key, over [`Storable::View`]. Bundles the three
/// things a root needs: it is [`Storable`] (bytes/views), it has an identity
/// ([`Orderable`]), and it knows how to compare views. For a rkyv root,
/// `cmp_view` delegates to [`ArchivedOrd::cmp_archived_field`]; for a
/// native root (e.g. `u64`) it compares decoded scalars directly.
///
/// This trait — not raw archived access — is what keeps a *key*'s byte format
/// as abstract as a *value*'s: routing `Key::compare` through `Storable::View`
/// is why native keys, whose bytes are not `Archived<Self>`, compare
/// correctly.
pub trait KeyOrd: Storable + Orderable {
    fn cmp_view(a: &Self::View<'_>, b: &Self::View<'_>) -> ::core::cmp::Ordering;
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
pub trait ArchivedOrd: Orderable + RkyvAdmitted {
    fn cmp_archived_field(
        a: &::rkyv::Archived<Self>,
        b: &::rkyv::Archived<Self>,
    ) -> ::core::cmp::Ordering;
}

/// Key-position counterpart to `ValueBytes`. A *separate* type on purpose:
/// `type_name` lives on `Value` and there's only one per type, so a key must
/// be a different type than the same payload used as a value to carry the
/// extra `{ORDER_ID:…}` segment.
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
        let storage = StorageId::new(S::STORAGE_SCHEMA.render()).encoded();
        let order = OrderId::new(S::ORDER_SCHEMA.render()).encoded();
        ::redb::TypeName::new(&format!("{storage}{order}"))
    }
}

impl<S: KeyOrd + ?Sized> ::redb::Key for KeyBytes<S> {
    fn compare(a: &[u8], b: &[u8]) -> ::core::cmp::Ordering {
        S::cmp_view(&S::view_or_panic(a), &S::view_or_panic(b))
    }
}

/// Declarative comparison semantics. Shares the storage-identity grammar.
///
/// The leaf vocabulary is where comparison policy lives and is deliberately
/// distinct from storage identity. `String` and `str` share `Leaf("str")`;
/// `Vec<u8>` retains its sequence structure as `Seq(Leaf("u8"))`. Floats are
/// storage-only and have no ordering schema.
pub enum OrderSchema {
    /// A named native comparison: `"u64"`, `"str"`, `"unit"`, …
    Leaf(&'static str),
    /// Lexicographic over elements. Covers `Vec<T>` and `[T; N]` alike —
    /// identical comparison semantics, hence identical identities (array
    /// lengths always match; a shorter `Vec` prefix orders first).
    Seq(&'static OrderSchema),
    /// `None < Some`, then the inner comparison.
    Optional(&'static OrderSchema),
    /// Positional lexicographic. Actual Rust tuples are supported only in
    /// nested archived positions at arities one through twelve, including
    /// `(T,)`; tuple structs may still be derived root keys. An empty tuple
    /// shape renders as `()`.
    Tuple(&'static [&'static OrderSchema]),
    /// Field-by-field lexicographic in the listed order. Names distinguish
    /// "by `a` then `b`" from "by `b` then `a`" when field types coincide.
    /// Fields render as one `<...>` group; a fieldless declaration renders as
    /// `<>`, distinct from `Leaf("unit")` as `unit`, `Tuple(&[])` as `()`, and
    /// `Variants(&[])` as `[]`.
    Fields(&'static [OrderField]),
    /// Discriminant first — declaration order, so reordering variants changes
    /// both the order and the identity — then the payload.
    Variants(&'static [OrderVariant]),
}

impl OrderSchema {
    /// Persistent format. Every composite construct renders as one balanced
    /// delimited group. Terminals are non-empty and contain no grammar
    /// characters. The shared payload grammar reserves `!`, `(`, `)`, `?`,
    /// `;`, `,`, `:`, `<`, `>`, `[`, `]`, and `|`; the ID envelope additionally
    /// reserves `{` and `}`.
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
            OrderSchema::Fields(fields) => format!(
                "<{}>",
                fields
                    .iter()
                    .map(|f| f.render())
                    .collect::<Vec<_>>()
                    .join(",")
            ),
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
    /// `OrderSchema::Leaf("unit")`, tuple variants to `OrderSchema::Tuple`, and
    /// struct variants to `OrderSchema::Fields`.
    pub schema: &'static OrderSchema,
}

impl OrderVariant {
    pub fn render(&self) -> String {
        // No extra wrapping: `[`/`]` and `|` delimit the variant list, and
        // each payload is either a terminal or one balanced composite group.
        format!("{}:{}", self.name, self.schema.render())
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
        format!("{{{}{}}}", Self::KEY, &self.0)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn order_id_round_trips_representative_payloads() {
        for payload in [
            "u8",
            "<>",
            "()",
            "[]",
            "(u8,)",
            "<(field:?(u8)),(other:[A:unit|B:(u16,)])>",
            "<(ORDER_ID:u8),(STORAGE_ID:str)>",
            "schema-\u{03b4}",
        ] {
            let id = OrderId::new(payload.to_owned());
            let encoded = format!("{{{}{payload}}}", OrderId::KEY);

            assert_eq!(id.encoded(), encoded);
            assert_eq!(OrderId::try_from_encoded(&encoded), Some(id));
        }

        let id = OrderId::new("x".repeat(4096));
        let encoded = id.encoded();

        assert_eq!(OrderId::try_from_encoded(&encoded), Some(id));
    }

    #[test]
    fn ids_extract_independently_from_complete_type_names() {
        let storage = StorageId::new("<(STORAGE_ID:u8),(value:string)>".to_owned());
        let order = OrderId::new("<(ORDER_ID:u8),(value:str)>".to_owned());
        let generated = format!("{}{}", storage.encoded(), order.encoded());
        let reversed = format!("{}{}", order.encoded(), storage.encoded());
        let extended = format!(
            "{{FUTURE_ID:alpha}}{}{{AUXILIARY_ID:beta:gamma}}{}",
            storage.encoded(),
            order.encoded(),
        );

        for type_name in [generated, reversed, extended] {
            assert_eq!(
                StorageId::try_from_encoded(&type_name),
                Some(storage.clone())
            );
            assert_eq!(OrderId::try_from_encoded(&type_name), Some(order.clone()));
        }
    }

    #[test]
    fn id_key_text_inside_payloads_is_not_an_envelope_segment() {
        let storage = StorageId::new("<(STORAGE_ID:u8),(ORDER_ID:string)>".to_owned());
        let order = OrderId::new("<(ORDER_ID:u8),(STORAGE_ID:str)>".to_owned());
        let type_name = format!(
            "{{FUTURE_ID:STORAGE_ID:shadow:ORDER_ID:shadow}}{}{}",
            storage.encoded(),
            order.encoded(),
        );

        assert_eq!(
            StorageId::try_from_encoded(&type_name),
            Some(storage.clone())
        );
        assert_eq!(OrderId::try_from_encoded(&type_name), Some(order.clone()));
        assert_eq!(StorageId::try_from_encoded(&order.encoded()), None);
        assert_eq!(OrderId::try_from_encoded(&storage.encoded()), None);
    }

    #[test]
    fn id_constructors_reject_empty_or_braced_payloads() {
        for payload in ["", "{", "}", "before{after", "before}after", "{ID:value}"] {
            assert!(
                std::panic::catch_unwind(|| StorageId::new(payload.to_owned())).is_err(),
                "StorageId accepted invalid payload {payload:?}"
            );
            assert!(
                std::panic::catch_unwind(|| OrderId::new(payload.to_owned())).is_err(),
                "OrderId accepted invalid payload {payload:?}"
            );
        }
    }

    #[test]
    fn id_extractors_reject_malformed_type_names() {
        for type_name in [
            "",
            "plain",
            "{",
            "}",
            "{}",
            "{:payload}",
            "{MISSING_DELIMITER}",
            "{EMPTY_PAYLOAD:}",
            "{STORAGE_ID:}",
            "{ORDER_ID:}",
            "prefix{STORAGE_ID:u8}",
            "{STORAGE_ID:u8}suffix",
            "{STORAGE_ID:u8}between{ORDER_ID:u8}",
            "{STORAGE_ID:u8",
            "{STORAGE_ID:u8}}",
            "}{STORAGE_ID:u8}",
            "{{STORAGE_ID:u8}}",
            "{STORAGE_ID:u8{ORDER_ID:u8}}",
            "{STORAGE_ID:u8}{ORDER_ID:}",
            "{STORAGE_ID:u8}{MISSING_DELIMITER}",
            "{FUTURE_ID:valid}{",
        ] {
            assert!(
                std::panic::catch_unwind(|| StorageId::try_from_encoded(type_name)).is_err(),
                "StorageId accepted malformed type name {type_name:?}"
            );
            assert!(
                std::panic::catch_unwind(|| OrderId::try_from_encoded(type_name)).is_err(),
                "OrderId accepted malformed type name {type_name:?}"
            );
        }
    }

    #[test]
    #[should_panic(expected = "type name contains more than one `ORDER_ID:` segment")]
    fn order_id_rejects_duplicate_segments() {
        let _ = OrderId::try_from_encoded("{ORDER_ID:u8}{FUTURE_ID:middle}{ORDER_ID:str}");
    }

    #[test]
    fn order_schema_render_goldens() {
        assert_eq!(
            OrderSchema::Fields(&[
                OrderField {
                    name: "a",
                    schema: &OrderSchema::Leaf("u8"),
                },
                OrderField {
                    name: "b",
                    schema: &OrderSchema::Leaf("str"),
                },
            ])
            .render(),
            "<(a:u8),(b:str)>"
        );

        let empty_fields = OrderSchema::Fields(&[]).render();
        let unit = OrderSchema::Leaf("unit").render();
        let empty_tuple = OrderSchema::Tuple(&[]).render();
        let empty_variants = OrderSchema::Variants(&[]).render();

        assert_eq!(empty_fields, "<>");
        assert_eq!(unit, "unit");
        assert_eq!(empty_tuple, "()");
        assert_eq!(empty_variants, "[]");
        assert_eq!(
            OrderId::new(empty_fields.clone()).encoded(),
            "{ORDER_ID:<>}"
        );
        assert_ne!(empty_fields, unit);
        assert_ne!(empty_fields, empty_tuple);
        assert_ne!(empty_fields, empty_variants);
        assert_ne!(unit, empty_tuple);
        assert_ne!(unit, empty_variants);
        assert_ne!(empty_tuple, empty_variants);

        assert_eq!(
            OrderSchema::Variants(&[
                OrderVariant {
                    name: "Unit",
                    schema: &OrderSchema::Leaf("unit"),
                },
                OrderVariant {
                    name: "EmptyTuple",
                    schema: &OrderSchema::Tuple(&[]),
                },
                OrderVariant {
                    name: "EmptyFields",
                    schema: &OrderSchema::Fields(&[]),
                },
            ])
            .render(),
            "[Unit:unit|EmptyTuple:()|EmptyFields:<>]"
        );
    }

    #[test]
    fn order_tuple_render_goldens() {
        let sequence = OrderSchema::Seq(&OrderSchema::Leaf("u8")).render();
        let one_tuple = <(u8,) as Orderable>::ORDER_SCHEMA.render();

        assert_eq!(sequence, "(u8)");
        assert_eq!(one_tuple, "(u8,)");
        assert_ne!(sequence, one_tuple);
        assert_eq!(
            <(
                u8, u16, u32, u64, u128, i8, i16, i32, i64, i128, bool, char,
            ) as Orderable>::ORDER_SCHEMA
                .render(),
            "(u8,u16,u32,u64,u128,i8,i16,i32,i64,i128,bool,char)"
        );
    }

    #[test]
    fn order_nested_render_golden() {
        assert_eq!(
            OrderSchema::Tuple(&[
                &OrderSchema::Fields(&[OrderField {
                    name: "a",
                    schema: &OrderSchema::Leaf("u8"),
                }]),
                &OrderSchema::Optional(&OrderSchema::Fields(&[OrderField {
                    name: "b",
                    schema: &OrderSchema::Leaf("u16"),
                }])),
                &OrderSchema::Seq(&OrderSchema::Fields(&[OrderField {
                    name: "c",
                    schema: &OrderSchema::Leaf("str"),
                }])),
                &OrderSchema::Variants(&[OrderVariant {
                    name: "V",
                    schema: &OrderSchema::Fields(&[OrderField {
                        name: "d",
                        schema: &OrderSchema::Leaf("bool"),
                    }]),
                }]),
            ])
            .render(),
            "(<(a:u8)>,?(<(b:u16)>),(<(c:str)>),[V:<(d:bool)>])"
        );
    }

    #[test]
    fn order_fields_do_not_collide_with_tuple_structure() {
        let sequence_of_fields = OrderSchema::Seq(&OrderSchema::Fields(&[
            OrderField {
                name: "a",
                schema: &OrderSchema::Leaf("u8"),
            },
            OrderField {
                name: "b",
                schema: &OrderSchema::Leaf("u16"),
            },
        ]));
        let tuple_of_fields = OrderSchema::Tuple(&[
            &OrderSchema::Fields(&[OrderField {
                name: "a",
                schema: &OrderSchema::Leaf("u8"),
            }]),
            &OrderSchema::Fields(&[OrderField {
                name: "b",
                schema: &OrderSchema::Leaf("u16"),
            }]),
        ]);

        assert_eq!(sequence_of_fields.render(), "(<(a:u8),(b:u16)>)");
        assert_eq!(tuple_of_fields.render(), "(<(a:u8)>,<(b:u16)>)");
        assert_ne!(sequence_of_fields.render(), tuple_of_fields.render());
    }

    #[test]
    fn order_fields_do_not_flatten_inside_tuples() {
        let grouped_fields = OrderSchema::Tuple(&[
            &OrderSchema::Fields(&[
                OrderField {
                    name: "a",
                    schema: &OrderSchema::Leaf("u8"),
                },
                OrderField {
                    name: "b",
                    schema: &OrderSchema::Leaf("u16"),
                },
            ]),
            &OrderSchema::Leaf("bool"),
        ]);
        let separate_fields = OrderSchema::Tuple(&[
            &OrderSchema::Fields(&[OrderField {
                name: "a",
                schema: &OrderSchema::Leaf("u8"),
            }]),
            &OrderSchema::Fields(&[OrderField {
                name: "b",
                schema: &OrderSchema::Leaf("u16"),
            }]),
            &OrderSchema::Leaf("bool"),
        ]);

        assert_eq!(grouped_fields.render(), "(<(a:u8),(b:u16)>,bool)");
        assert_eq!(separate_fields.render(), "(<(a:u8)>,<(b:u16)>,bool)");
        assert_ne!(grouped_fields.render(), separate_fields.render());
    }
}
