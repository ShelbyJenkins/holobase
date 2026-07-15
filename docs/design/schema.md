RedbDber shared schema design

# Purpose

`Schema` is the single persistent language used to describe stored structure and
comparison behavior. Storage and ordering construct separate schema values and
render them with the same grammar implementation.

Sharing the language does not merge the projections. A type may deliberately
have different storage and ordering schemas, and each projection remains the
input to a different persistent ID.

# Vocabulary

The schema language contains the union of nodes required by both projections.

| Node | Meaning |
| --- | --- |
| `Newtype` | a nominal root wrapper |
| `Leaf` | a project-owned terminal token |
| `Sequence` | a lexicographic or structurally repeated child |
| `Optional` | an optional child |
| `Array` | a fixed-length repeated child |
| `Tuple` | a positional group in declaration order |
| `IndexedTuple` | a reordered or projected positional group retaining source indices |
| `Fields` | a named field group |
| `Variants` | a named variant group |
| `Desc` | a child compared in descending direction |

`SchemaEntry` is the one named-entry shape. `Fields` and `Variants` both use it;
the enclosing node determines the punctuation and meaning of each entry.

`SchemaIndex` is the indexed-entry shape. It retains the original source index
and child schema for an `IndexedTuple` member.

The schema value has no storage-or-ordering role flag. The associated constant
that owns the value establishes its role, and each projection controls which
nodes it emits.

# Rendering grammar

`Schema::render` is the sole renderer. It emits no whitespace and maps nodes to
the following persistent text.

| Schema shape | Render |
| --- | --- |
| `Newtype(name, inner)` | `!name(inner)` |
| `Leaf(token)` | `token` |
| `Sequence(inner)` | `(inner)` |
| `Optional(inner)` | `?(inner)` |
| `Array(length, inner)` | `(inner;length)` |
| empty `Tuple` | `()` |
| one-element `Tuple` | `(inner,)` |
| multi-element `Tuple` | `(a,b)` |
| empty `IndexedTuple` | `()` |
| one-element `IndexedTuple` | `(index:inner,)` |
| multi-element `IndexedTuple` | `(first_index:a,second_index:b)` |
| empty `Fields` | `<>` |
| one-entry `Fields` | `<(name:schema)>` |
| multi-entry `Fields` | `<(first_name:a),(second_name:b)>` |
| empty `Variants` | `[]` |
| one-entry `Variants` | `[name:schema]` |
| multi-entry `Variants` | `[first_name:a|second_name:b]` |
| `Desc(inner)` | `~(inner)` |

Names such as `inner`, `name`, `first_index`, and `length` in the table are
metavariables, not emitted text. Additional tuple and entry members repeat the
separator shown for the multi-member form.

Leaf tokens, newtype names, field names, and variant names are non-empty and do
not contain grammar characters. The grammar reserves `!`, `~`, `(`, `)`, `?`,
`;`, `,`, `:`, `<`, `>`, `[`, `]`, and `|`. The ID envelope additionally
reserves `{` and `}`. Array lengths and source indices render as unsigned
decimal integers.

Every composite child remains within its own balanced group. Rendering never
flattens a nested field, tuple, or variant group.

# Structural distinctions

The four empty forms carry different persistent meanings.

| Meaning | Schema shape | Render |
| --- | --- | --- |
| empty named shape | `Fields(&[])` | `<>` |
| empty positional shape | `Tuple(&[])` or `IndexedTuple(&[])` | `()` |
| empty enum | `Variants(&[])` | `[]` |
| native unit or unit variant | `Leaf("unit")` | `unit` |

A sequence containing `x` renders as `(x)`. A one-element positional group
renders as `(x,)`; the trailing comma is required to keep those meanings
distinct.

# Storage projection

`Storable::STORAGE_SCHEMA` describes a standalone stored root.
`RkyvAdmitted::SCHEMA` supplies the storage projection for recursively archived
types. Storage recursion always follows storage schema constants.

The storage projection includes every stored field, including fields marked as
payload. It preserves field and variant declaration order, fixed-array length,
and nominal root-newtype names. Comparison position and descending direction do
not affect it.

Storage emits `Newtype` and `Array`, while ordering does not. It also
uses the common `Leaf`, `Sequence`, `Optional`, `Tuple`, `Fields`, and `Variants`
nodes. For example, `String` uses the storage leaf `string`, and `[T; N]` uses
`Array` so `N` remains part of storage compatibility.

# Ordering projection

`Orderable::ORDER_SCHEMA` describes persistent comparison behavior. Ordering
recursion always follows ordering schema constants.

The ordering projection omits payload fields, emits participating children in
resolved comparison order, records enum variants in resolved rank order, and
wraps descending children in `Desc`. An indexed positional group retains source
indices when comparison order or participation differs from declaration shape.

Ordering emits `IndexedTuple` and `Desc`, while storage does not. It
also uses the common `Leaf`, `Sequence`, `Optional`, `Tuple`, `Fields`, and
`Variants` nodes. For example, `String` uses the ordering leaf `str`, and
`[T; N]` uses `Sequence` because fixed length does not change lexicographic
comparison semantics.

The ordering projection never emits `Newtype`. A root key newtype delegates its
ordering schema to the inner key because the wrapper does not alter comparison.

# Persistent identities

A schema value is not itself a storage or ordering identity. Rendering a
storage projection supplies the payload for `StorageId`, encoded as
`{STORAGE_ID:...}`. Rendering an ordering projection supplies the payload for
`OrderId`, encoded as `{ORDER_ID:...}`.

Stored value type names contain the storage segment. Key type names contain the
storage segment followed by the ordering segment. The wrappers, constants, and
segments remain separate so storage drift and ordering drift are validated as
independent compatibility dimensions.

Changing a rendered storage projection is a storage migration. Changing a
rendered ordering projection is an ordering migration. A renderer or delimiter
change affects every identity whose projection uses that grammar production and
is therefore a persistent-format change.
