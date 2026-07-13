//! Admission and root storage for the direct redb-backed rkyv path.
//!
//! [`Storable`] says how a root is encoded and read. [`RkyvAdmitted`] answers a
//! different question about every type reachable from that root through the
//! archived graph: does its archived form require only byte alignment? Roots
//! and reachable types are different sets, so admission lives on its own
//! marker. A nested type such as `String` already has a native `Storable`
//! meaning that is independent of its archived shape.
//!
//! The division of responsibility is explicit:
//!
//! - This module owns the marker, compile-time gates, schema grammar, root
//!   storage contract, and redb adapter.
//! - [`native`](super::native) owns the audited floor of foreign types.
//! - `#[redbdber::value]` and `#[derive(RkyvAdmitted)]` inspect user structs and
//!   enums. Their admission impls place span-preserving
//!   `assert_admitted::<member>()` calls in `STRUCTURE_CHECK`, then emit the
//!   eager root witness and, for structs, the size-sum cross-check.
//!   `#[redbdber::value]` also emits the root [`Storable`] impl.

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

/// What a table column is parameterised over: how one payload type is stored
/// as opaque bytes and read back — fallibly — as a borrowed view or an owned
/// value.
///
/// Native roots are implemented in [`native`](super::native). The
/// `#[redbdber::value]` attribute emits this impl for archived user roots, and
/// the trait remains deliberately unsealed for downstream manual codecs.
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
/// reachable structure declared by `T`. The derive emits this gate as an eager
/// witness and at the archived root codec entry points.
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
    /// A positional declaration shape. Actual Rust tuples are admitted only in
    /// nested archived positions at arities one through twelve, including
    /// `(T,)`; tuple structs may still be derived storage roots. An empty tuple
    /// shape renders as `()`.
    Tuple(&'static [&'static StorageSchema]),
    /// Named fields in declaration order, rendered as one `<...>` group. A
    /// fieldless struct uses `Fields(&[])` and renders as `<>`, distinct from
    /// `Leaf("unit")` as `unit`, `Tuple(&[])` as `()`, and `Variants(&[])` as
    /// `[]`.
    Fields(&'static [StorageField]),
    Variants(&'static [StorageVariant]),
}

impl StorageSchema {
    /// Persistent format. Every composite construct renders as one balanced
    /// delimited group. Terminals are non-empty and contain no grammar
    /// characters. The payload grammar reserves `!`, `~`, `(`, `)`, `?`, `;`,
    /// `,`, `:`, `<`, `>`, `[`, `]`, and `|`; the ID envelope additionally reserves
    /// `{` and `}`.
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
            StorageSchema::Fields(fields) => format!(
                "<{}>",
                fields
                    .iter()
                    .map(|f| f.render())
                    .collect::<Vec<_>>()
                    .join(",")
            ),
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
    /// Payload shape. The derive maps unit variants to
    /// `StorageSchema::Leaf("unit")`, tuple variants to `StorageSchema::Tuple`,
    /// and struct variants to `StorageSchema::Fields`.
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

    /// Constructs an ID from a rendered storage schema.
    ///
    /// The payload may contain `STORAGE_ID:` because braces, not key text,
    /// delimit the envelope. Empty payloads are not identities, and braces are
    /// reserved for framing; either condition panics.
    #[track_caller]
    pub fn new(id: String) -> Self {
        assert!(
            !id.is_empty() && !id.contains('{') && !id.contains('}'),
            "storage id payload must be non-empty and must not contain '{{' or '}}'"
        );
        Self(id)
    }

    pub fn encoded(&self) -> String {
        format!("{{{}{}}}", Self::KEY, &self.0)
    }

    /// Extracts a `StorageId` from a trusted RedbDber type name.
    ///
    /// The input must consist entirely of one or more `{KEY:payload}` segments
    /// with non-empty keys and payloads. A well-formed type name with no
    /// storage segment returns `None`. Malformed framing or more than one
    /// storage segment is an internal or on-disk invariant violation and
    /// intentionally panics rather than producing a recoverable parse error.
    #[track_caller]
    pub fn try_from_encoded(type_name: &str) -> Option<Self> {
        Self::extract_id_segment(type_name, Self::KEY).map(|id| Self::new(id.to_owned()))
    }

    /// Parses the shared RedbDber ID envelope and returns the payload for
    /// `key`. Other well-formed keys are validated and ignored so additional
    /// ID segments using the same framing remain forward-compatible.
    #[track_caller]
    pub(super) fn extract_id_segment<'a>(type_name: &'a str, key: &str) -> Option<&'a str> {
        if type_name.is_empty() {
            panic!("type name contains no id segments");
        }

        let Some(key_name) = key.strip_suffix(':') else {
            panic!("id keys must end with ':'");
        };
        if key_name.is_empty()
            || key_name.contains(':')
            || key_name.contains('{')
            || key_name.contains('}')
        {
            panic!("id keys must be a non-empty unbraced name without ':'");
        }

        let mut id = None;
        let mut rest = type_name;

        while !rest.is_empty() {
            let Some(segment) = rest.strip_prefix('{') else {
                panic!("type name contains data outside an id segment");
            };
            let Some(end) = segment.find('}') else {
                panic!("type name contains an unclosed id segment");
            };

            let value = &segment[..end];
            rest = &segment[end + 1..];

            if value.contains('{') {
                panic!("type name contains a nested id segment");
            }

            let Some((segment_key, segment_payload)) = value.split_once(':') else {
                panic!("type name contains an id segment without a ':' delimiter");
            };
            if segment_key.is_empty() {
                panic!("type name contains an id segment with an empty key");
            }
            if segment_payload.is_empty() {
                panic!("type name contains an id segment with an empty payload");
            }

            if segment_key != key_name {
                continue;
            }
            if id.is_some() {
                panic!("type name contains more than one `{key}` segment");
            }

            id = Some(segment_payload);
        }

        id
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storage_id_round_trips_representative_payloads() {
        for payload in [
            "u8",
            "<>",
            "()",
            "[]",
            "(u8,)",
            "<(field:?(u8)),(other:[A:unit|B:(u16,)])>",
            "<(STORAGE_ID:u8),(ORDER_ID:string)>",
            "schema-\u{03b4}",
        ] {
            let id = StorageId::new(payload.to_owned());
            let encoded = format!("{{{}{payload}}}", StorageId::KEY);

            assert_eq!(id.encoded(), encoded);
            assert_eq!(StorageId::try_from_encoded(&encoded), Some(id));
        }

        let id = StorageId::new("x".repeat(4096));
        let encoded = id.encoded();

        assert_eq!(StorageId::try_from_encoded(&encoded), Some(id));
    }

    #[test]
    fn storage_id_returns_none_for_well_formed_nonmatching_segments() {
        assert_eq!(
            StorageId::try_from_encoded(concat!(
                "{ORDER_ID:<(field:u8)>}",
                "{FUTURE_ID:STORAGE_ID:shadow}",
                "{STORAGE_ID_EXTRA:near-miss}",
                "{XSTORAGE_ID:near-miss}",
            )),
            None
        );
    }

    #[test]
    #[should_panic(expected = "type name contains more than one `STORAGE_ID:` segment")]
    fn storage_id_rejects_duplicate_segments() {
        let _ = StorageId::try_from_encoded("{STORAGE_ID:u8}{FUTURE_ID:middle}{STORAGE_ID:string}");
    }

    #[test]
    fn storage_schema_render_goldens() {
        assert_eq!(
            StorageSchema::Fields(&[
                StorageField {
                    name: "a",
                    schema: &StorageSchema::Leaf("u8"),
                },
                StorageField {
                    name: "b",
                    schema: &StorageSchema::Leaf("string"),
                },
            ])
            .render(),
            "<(a:u8),(b:string)>"
        );
        assert_eq!(
            StorageSchema::Array(
                4,
                &StorageSchema::Fields(&[StorageField {
                    name: "item",
                    schema: &StorageSchema::Leaf("u8"),
                }]),
            )
            .render(),
            "(<(item:u8)>;4)"
        );
        assert_eq!(
            StorageSchema::Newtype("UserId", &StorageSchema::Leaf("u64")).render(),
            "!UserId(u64)"
        );

        let empty_fields = StorageSchema::Fields(&[]).render();
        let unit = StorageSchema::Leaf("unit").render();
        let empty_tuple = StorageSchema::Tuple(&[]).render();
        let empty_variants = StorageSchema::Variants(&[]).render();

        assert_eq!(empty_fields, "<>");
        assert_eq!(unit, "unit");
        assert_eq!(empty_tuple, "()");
        assert_eq!(empty_variants, "[]");
        assert_eq!(
            StorageId::new(empty_fields.clone()).encoded(),
            "{STORAGE_ID:<>}"
        );
        assert_ne!(empty_fields, unit);
        assert_ne!(empty_fields, empty_tuple);
        assert_ne!(empty_fields, empty_variants);
        assert_ne!(unit, empty_tuple);
        assert_ne!(unit, empty_variants);
        assert_ne!(empty_tuple, empty_variants);

        assert_eq!(
            StorageSchema::Variants(&[
                StorageVariant {
                    name: "Unit",
                    schema: &StorageSchema::Leaf("unit"),
                },
                StorageVariant {
                    name: "EmptyTuple",
                    schema: &StorageSchema::Tuple(&[]),
                },
                StorageVariant {
                    name: "EmptyFields",
                    schema: &StorageSchema::Fields(&[]),
                },
            ])
            .render(),
            "[Unit:unit|EmptyTuple:()|EmptyFields:<>]"
        );
    }

    #[test]
    fn storage_tuple_render_goldens() {
        let sequence = StorageSchema::List(&StorageSchema::Leaf("u8")).render();
        let one_tuple = <(u8,) as RkyvAdmitted>::SCHEMA.render();

        assert_eq!(sequence, "(u8)");
        assert_eq!(one_tuple, "(u8,)");
        assert_ne!(sequence, one_tuple);
        assert_eq!(
            <(
                u8, u16, u32, u64, u128, i8, i16, i32, i64, i128, bool, char,
            ) as RkyvAdmitted>::SCHEMA
                .render(),
            "(u8,u16,u32,u64,u128,i8,i16,i32,i64,i128,bool,char)"
        );
    }

    #[test]
    fn storage_nested_render_golden() {
        assert_eq!(
            StorageSchema::Tuple(&[
                &StorageSchema::Fields(&[StorageField {
                    name: "a",
                    schema: &StorageSchema::Leaf("u8"),
                }]),
                &StorageSchema::Optional(&StorageSchema::Fields(&[StorageField {
                    name: "b",
                    schema: &StorageSchema::Leaf("u16"),
                }])),
                &StorageSchema::List(&StorageSchema::Fields(&[StorageField {
                    name: "c",
                    schema: &StorageSchema::Leaf("string"),
                }])),
                &StorageSchema::Variants(&[StorageVariant {
                    name: "V",
                    schema: &StorageSchema::Fields(&[StorageField {
                        name: "d",
                        schema: &StorageSchema::Leaf("bool"),
                    }]),
                }]),
            ])
            .render(),
            "(<(a:u8)>,?(<(b:u16)>),(<(c:string)>),[V:<(d:bool)>])"
        );
    }

    #[test]
    fn storage_fields_do_not_collide_with_tuple_structure() {
        let list_of_fields = StorageSchema::List(&StorageSchema::Fields(&[
            StorageField {
                name: "a",
                schema: &StorageSchema::Leaf("u8"),
            },
            StorageField {
                name: "b",
                schema: &StorageSchema::Leaf("u16"),
            },
        ]));
        let tuple_of_fields = StorageSchema::Tuple(&[
            &StorageSchema::Fields(&[StorageField {
                name: "a",
                schema: &StorageSchema::Leaf("u8"),
            }]),
            &StorageSchema::Fields(&[StorageField {
                name: "b",
                schema: &StorageSchema::Leaf("u16"),
            }]),
        ]);

        assert_eq!(list_of_fields.render(), "(<(a:u8),(b:u16)>)");
        assert_eq!(tuple_of_fields.render(), "(<(a:u8)>,<(b:u16)>)");
        assert_ne!(list_of_fields.render(), tuple_of_fields.render());
    }

    #[test]
    fn storage_fields_do_not_flatten_inside_tuples() {
        let grouped_fields = StorageSchema::Tuple(&[
            &StorageSchema::Fields(&[
                StorageField {
                    name: "a",
                    schema: &StorageSchema::Leaf("u8"),
                },
                StorageField {
                    name: "b",
                    schema: &StorageSchema::Leaf("u16"),
                },
            ]),
            &StorageSchema::Leaf("bool"),
        ]);
        let separate_fields = StorageSchema::Tuple(&[
            &StorageSchema::Fields(&[StorageField {
                name: "a",
                schema: &StorageSchema::Leaf("u8"),
            }]),
            &StorageSchema::Fields(&[StorageField {
                name: "b",
                schema: &StorageSchema::Leaf("u16"),
            }]),
            &StorageSchema::Leaf("bool"),
        ]);

        assert_eq!(grouped_fields.render(), "(<(a:u8),(b:u16)>,bool)");
        assert_eq!(separate_fields.render(), "(<(a:u8)>,<(b:u16)>,bool)");
        assert_ne!(grouped_fields.render(), separate_fields.render());
    }
}
