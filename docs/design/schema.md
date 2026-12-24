Holobase logical schema design

todo: most of this is documented in the schema module itself, so we can link there. This document should just explain why it exists, and what it does. It should not explain the actual syntax or implementation details.

# Purpose

`Schema` is the single persistent language for a logical column type. One schema describes the complete stored structure and records the occurrence-level metadata needed to recover that type's structural comparison.

Storage and ordering no longer construct separate schema projections. A standalone root exposes one value through `Storable::SCHEMA`, and recursively archived types contribute their complete shape through `RkyvAdmitted::SCHEMA`.

The distinction between storage and comparison still matters operationally:

- every schema child remains part of the stored structure;
- a payload marker excludes one occurrence from its enclosing comparison;
- ordering metadata records non-default local precedence without changing declaration shape;
- global codec and comparator algorithms remain persistent rules even when they are not represented by a separate schema node.

This document is normative for schema vocabulary, rendering, canonicalization, and identity. The storage and dering documents refer here rather than maintaining duplicate grammar sections.

# Vocabulary

The schema language contains the union of nodes needed to describe stored structure and comparison metadata.

| Node | Meaning |
| --- | --- |
| `Newtype` | a nominal standalone wrapper around another root contract |
| `Leaf` | a project-owned terminal token |
| `Sequence` | a variable-length repeated child |
| `Optional` | an optional child |
| `Array` | a fixed-length repeated child |
| `Tuple` | positional children in declaration order |
| `Fields` | named fields in declaration order |
| `Variants` | named variants in declaration order |
| `Order` | one participating child occurrence's resolved local comparison rank |
| `Payload` | one stored child occurrence excluded from its enclosing comparison |

`SchemaEntry` is the common named-entry shape used by `Fields` and `Variants`. The enclosing node determines the punctuation and whether an entry names a field or an enum variant.

`Order` and `Payload` are edge markers around a child schema. They describe one occurrence in its parent rather than changing the child type everywhere that type appears. A single occurrence cannot be both ordered and payload because a payload child has no local comparison rank.

The schema value has no column-role flag. Its associated constant establishes the owning type, while the ble role determines whether redb uses the comparator.

# Rendering grammar

`Schema::render` is the sole renderer. It emits no whitespace and maps schema values to the following persistent text.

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
| empty `Fields` | `<>` |
| one-entry `Fields` | `<(name:schema)>` |
| multi-entry `Fields` | `<(first:a),(second:b)>` |
| empty `Variants` | `[]` |
| one-entry `Variants` | `[name:schema]` |
| multi-entry `Variants` | `[first:a|second:b]` |
| `Order(position, inner)` | `order(position,inner)` |
| `Payload(inner)` | `payload(inner)` |

Names such as `inner`, `position`, `first`, and `length` in the table are metavariables, not emitted literals. Additional members repeat the separator shown by the multi-member form. Positions, lengths, and other numeric operands render as unsigned decimal integers.

Leaf tokens, newtype names, field names, and variant names are non-empty. They do not contain the punctuation reserved by the grammar: `!`, `(`, `)`, `?`, `;`, `,`, `:`, `<`, `>`, `[`, `]`, or `|`. Identity envelopes additionally reserve `{` and `}`. The words `order` and `payload` are reserved schema operators and are not available as unescaped terminal tokens or identifiers.

Every composite child remains within its own balanced group. Rendering never flattens a nested field, tuple, variant, payload, or ordering group. This makes the grammar stable and injective: two distinct schema trees  not intentionally share a rendering.

#tructural rules

## Complete stored shape

Every stored field and every enum variant payload remains in the schema. A payload wrapper changes comparison participation; it does not remove bytes, admission requirements, validation, source position, or reconstruction behavior.

Named and positional children remain in declaration order. The schema never reorders stored shape merely because comparison uses another precedence.

Field names, variant names, and declaration order are persistent. They preserve logical meaning when two components have the same child schema and ensure that a declaration reorder is not mistaken for an unchanged format.

Structural root type names are not recorded. Renaming a structurally derived struct or enum without changing its declaration shape does not change identity. A nominal root newtype is the deliberate exception because `wtype` records the wrapper's stable identifier.

## Payload occurrences

`Payload(inner)` marks one stored field occurrence that the enclosing structural comparator skips. The child schema remains complete inside the wrapper.

A payload occurrence may therefore contain ordering or payload metadata of its own. That nested metadata remains part of the recursively stored type identity even though the parent occurrence does not consult the child while comparing the parent.

Marking or unmarking a field as payload changes the schema identity in every column role, including ordinary values whose comparator redb never invokes. The schema describes one logical type, not one role-specific pjection.

## Local comparison precedence

Comparison order is resolved independently for each sibling group:

- the fields of one struct;
- the variants of one enum;
- the fields within one enum variant;
- the elements of one positional declaration.

Default precedence is declaration order after payload fields are excluded. A numeric position selects one rank in an exhaustive permutation of the participating children. If any participating child in a group is positioned, every participating child has a unique rank covering the complete local range. Position zero is the most significant child.

Ordering wrappers appear only when the resolved precedence differs from the default. In a non-default group, every participating child receives `Order(rank, inner)`, including a child whose resolved rank happens to equal its declaration rank. This records one complete local permutation rather than a collection of partial hints.

A canonical group has no `Order` wrappers. Explicit positions that reproduce declaration order therefore render exactly like an unannotated declaration and do not create a compatibility change.

Ordering metadata does not alter archived layout, byte encoding, admission, or declaration order. It only dermines the sequence in which the comparator consults participating children.

## Structural distinctions

The empty forms carry different persistent meanings.

| Declared meaning | Schema shape | Render |
| --- | --- | --- |
| empty named struct, unit struct, or empty named variant payload | `Fields(&[])` | `<>` |
| zero-field positional struct or variant payload | `Tuple(&[])` | `()` |
| enum with no variants | `Variants(&[])` | `[]` |
| native unit or a unit variant payload | `Leaf("unit")` | `unit` |

A sequence containing `x` renders as `(x)`. A one-element positional group renders as `(x,)`; the trailing comma keeps those meanings distinct.

Fixed arrays use `Array` because length is part of stored compatibility. Variable sequences use `Sequence`. Their comparison may follow the same lexicographic rule, but their stored structures are not interchangeable.

The tuple admission floor covers arities one through twelve in nested archived positions. Bare tuples do not thereby become standalone `Storable` roots. A derived tuple struct remains a supported structural root cause its enclosing declaration supplies the root contract and schema.

# Examples

A structural value with declaration-order comparison has no ordering wrappers:

```rust
#[holobase]
struct MyStruct {
    time: u64,
    other: String,
}
```

Its schema is:

```text
<(time:u64),(other:string)>
```

A nested value preserves its balanced child group:

```rust
#[holobase]
struct Mine {
    name: String,
    my_struct: MyStruct,
}
```

```text
<(name:string),(my_struct:<(time:u64),(other:string)>)>
```

A non-default comparison order and a payload field remain attached to their declaration-order occurrences:

```rust
#[holobase]
struct DispatchKey {
    #[holobase(1)]
    tenant: u64,
    #[holobase(0)]
    sequence: u64,
    #[holobase(payload)]
    annotation: String,
}
```

```text
<(tenant:order(1,u64)),(sequence:order(0,u64)),(annotation:payload(string))>
```

The first two fields stay in declaration order in the schema, while their wrappers record that `sequence` compares before `tenant`. The payload field remains stored and named but is skipped by the parent comparator.

A transparent nominal wrapper records its own persistent name:

```rust
#[holobase(newtype)]
struct UserId(u64);
```

```text
!UserId(u64)
```

e wrapper uses the inner root's bytes and comparison but remains a different logical column type.

# Persistent identity

That envelope is the redb type identity used for the logical column. The same type name is supplied when the column appears as an ordinary value, ordinary-table key, multimap key, or multimap member.

Changing any of the following changes the schema identity:

- stored structure or container kind;
- field, variant, or nominal wrapper names;
- declaration order;
- fixed-array length;
- a nested type's schema;
- payload participation;
- non-default resolved local precedence.

Adding or removing explicit positions that still resolve to declaration order does not change identity because the canonical schema contains no redundant ordering wrappers.

A schema value is not the whole persistent format. Leaf codecs, rkyv configuration, native comparison algorithms, sequence semantics, float `total_cmp`, and other global rules are part of the project-owned format contract. Changing such a rule can be incompatible even when the rendered schema is unchanged. Existing data must be migrated, and the database-format contract must be advanced explicitly, before such a change is used with an existing ordered table.

A changed schema is likewise a migration boundary. Holobase rejects the mismatch when opening an existing typed table; it does not infer how old bytes or ordering semantics map to the new declaration.
