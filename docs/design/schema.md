RedbDber logical schema design

# Purpose

`Schema` is the persistent language for a column's stored logical shape and
comparison behavior. One rendered schema supplies one `SchemaId`; storage and
ordering are not separate projections.

Root and archived-occurrence schemas remain independent values.
`Storable::SCHEMA` describes a standalone root, while
`RkyvAdmitted::SCHEMA` describes that type when reached in an archive.

# Vocabulary

| Node | Meaning |
| --- | --- |
| `Newtype` | a nominal standalone root wrapper |
| `Leaf` | a project-owned terminal token |
| `Boxed` | an out-of-line boxed child |
| `Sequence` | a variable-length repeated child |
| `Optional` | an optional child |
| `Array` | a fixed-length repeated child |
| `Tuple` | positional children in declaration order |
| `Fields` | named fields in declaration order |
| `Variants` | named variants in declaration order |
| `Order` | a stored occurrence with a non-default local comparison rank |
| `Payload` | a stored occurrence excluded from comparison |

`SchemaEntry` carries one persistent name and child schema for `Fields` and
`Variants`. The enclosing node determines the entry's punctuation and role.

`Order` and `Payload` annotate occurrences rather than child types. A type
can therefore participate normally in one field and be reordered or excluded
in another.

# Rendering grammar

`Schema::render` emits no whitespace.

| Schema shape | Render |
| --- | --- |
| `Newtype(name, inner)` | `!name(inner)` |
| `Leaf(token)` | `token` |
| `Boxed(inner)` | `box(inner)` |
| `Sequence(inner)` | `(inner)` |
| `Optional(inner)` | `?(inner)` |
| `Array(length, inner)` | `(inner;length)` |
| empty `Tuple` | `()` |
| one-element `Tuple` | `(inner,)` |
| multi-element `Tuple` | `(a,b)` |
| empty `Fields` | `<>` |
| one-entry `Fields` | `<(name:schema)>` |
| multi-entry `Fields` | `<(first:a),(second:b)>` |
| empty `Variants` | `[]` |
| one-entry `Variants` | `[name:schema]` |
| multi-entry `Variants` | `[First:a|Second:b]` |
| `Order(rank, inner)` | `order(rank,inner)` |
| `Payload(inner)` | `payload(inner)` |

Leaf tokens and persistent names are non-empty and contain no grammar
characters. The grammar reserves `!`, `(`, `)`, `?`, `;`, `,`, `:`,
`<`, `>`, `[`, `]`, and `|`. It also reserves the `box`, `order`,
and `payload` tokens. The schema ID envelope reserves `{` and `}`.

Every composite child remains inside a balanced group. A sequence `(x)` is
distinct from a one-element tuple `(x,)`.

# Structural distinctions

| Meaning | Schema shape | Render |
| --- | --- | --- |
| empty named shape | `Fields(&[])` | `<>` |
| empty positional shape | `Tuple(&[])` | `()` |
| empty enum | `Variants(&[])` | `[]` |
| native unit or unit variant | `Leaf("unit")` | `unit` |

Structural Rust type names are omitted. Field names, variant names, declaration
shape, and declaration order remain persistent. Nominal newtypes deliberately
include their wrapper name.

Non-default local order is recorded without rearranging stored structure. Each
participating occurrence receives its resolved rank through `Order`.
`Payload` keeps an occurrence in the stored schema and admission graph while
removing it from comparison.

# Native and archived identities

The fixed-width non-zero leaves are `nonzero_u8`, `nonzero_u16`,
`nonzero_u32`, `nonzero_u64`, `nonzero_u128`, `nonzero_i8`,
`nonzero_i16`, `nonzero_i32`, `nonzero_i64`, and `nonzero_i128`.
Each is shared by its root and archived occurrence.

Raw byte roots use the `bytes` leaf. Both `[u8]` and standalone `Vec<u8>`
render as `bytes`. An archived `Vec<u8>` remains a generic sequence and
renders as `(u8)`. A fixed `[u8; N]` root renders as `(u8;N)`.

`PhantomData<T>` renders as the parameter-erased `phantom` leaf.

`Result<T, E>` is archived-only. Its variants are recorded as `Ok` followed
by `Err`, each with a one-element tuple payload. For example,
`Result<u8, i16>` renders as `[Ok:(u8,)|Err:(i16,)]`.

`Box<T>` is archived-only and renders as `box(inner)`. `Boxed(inner)` is
distinct from inline `inner` and from the nominal root
`Newtype(name, inner)`.

# Persistent identity

A rendered schema payload is wrapped as `{SCHEMA_ID:payload}` and used in the
redb column type name. The schema is independent of Rust memory layout,
compiler field offsets, allocation placement, and archive pointer values.

Changing a rendered schema is a persistent compatibility change. Adding a new
supported type does not change existing renders; using it in a root or archived
structure changes that column's schema naturally. Applications use their table
identity version for migrations rather than a global database-format version.
