RedbDber ordering design

# redb ordering behavior

The redb `Key` trait is required for table keys and for values in multimap tables.

```rust
fn compare(data1: &[u8], data2: &[u8]) -> Ordering;
```

Comparator *equality is key identity*. A table can contain at most one entry for keys that compare equal, regardless of whether their stored bytes differ. Consequently, a comparator must return `Equal` only for the same logical key. Therefore, *Duplicate keys are never allowed*. If two types compare equal, redb treats them as the same type. 

Ordinary tables and multimap tables apply this rule differently:

* `BTreeMap<K, V>` equivalent tables: Duplicate values are allowed for disparate keys.
* `BTreeMap<K, BTreeSet<V>>` equivalent 'multimap' tables: values must implement the `Key` trait and values cannot appear more than once under the same key.

`Key::compare` has no error channel. Invalid key bytes therefore cannot be reported as an ordinary codec error during comparison. Validation or decoding failure is treated as an invariant violation and causes comparison to panic.

# Zero-copy archived comparison and short-circuiting

A conventional encoded key must usually be fully deserialized before its Rust `Ord` implementation can run. This is costly because ordering is hot-path work: lookups, inserts, removals, range scans, cursor movement, and tree maintenance may compare a key many times during one logical operation.A lot of those bytes moved around might never even be used for actual ordering operations.

An rkyv archive can instead be validated and compared through its archived view. The comparator walks fields in ordering sequence and stops as soon as the result is known. It does not deserialize either key into its owned Rust type.

```rust
struct ScheduledJob {
    time: u64,
    other: String,
}

fn example_archived_compare(
    a: &Archived<ScheduledJob>,
    b: &Archived<ScheduledJob>,
) -> Ordering {
    match a.time.cmp(&b.time) {
        Ordering::Equal => a.other.as_bytes().cmp(b.other.as_bytes()),
        ordering => ordering,
    }
}
```

In this example, `other` is compared only when `time` is equal. If `time` determines the result, the string is not compared, allocated, or materialized as an owned `String`.

> A benchmark of archived short-circuit comparison against full deserialization showed a significant improvement.

# Ordering contract

Ordering must guarantee totality, determinism, and equality for **identical** objects.

Changes in order cause changes in database behavior: lookups may miss existing keys, range boundaries may select the wrong records, removals may target the wrong key, and iteration may no longer follow the tree's physical order. Therefore, ordering compatibility is independent from storage compatibility. 

A key's redb type identity contains both its storage identity and its ordering identity as part of it's `type_name`. 

Changes cannot be detected at compile time, so they will be detected and returned as errors on database open, before any record is accessed.

This rule is recursive. If type `Bar` changes its ordering, than `Foo(Bar)` also changes it's ordering.

# Ordering roles

Ordering is split into three roles .

`Orderable` declares the persistent comparison identity of a type. It does not require the type to be a standalone stored root. Containers and other types that appear only inside an archived key can therefore contribute ordering identity without implementing the key storage contract.

`KeyOrd` defines how a standalone stored key/multi-mapped value is compared through its `Storable` view. Native roots compare decoded or borrowed native views. Archived roots compare validated archived views.

`ArchivedOrd` defines how a type is compared when it appears inside an rkyv archive. Composite archived keys use it recursively and stop at the first unequal component.

`KeyBytes` is an adapter that combines these traits and implements redb's `Key` trait over opaque bytes. 

The root and archived-field distinction is required even for simple types. A `u64` stored as a native root is decoded from RedbDber's little-endian root encoding before comparison. The same `u64` inside an archived struct is compared through rkyv's archived scalar representation.

# Root newtypes

A `#[redbdber::key(newtype)]` root delegates `ORDER_SCHEMA` and root comparison
through `KeyOrd` to its inner key. Its wrapper name is absent from `ORDER_ID`
because the wrapper does not alter what is compared. The nominal distinction is
supplied by the wrapper's `STORAGE_ID`.

`OrderSchema` has no `Newtype` variant. The wrapper does not receive
`ArchivedOrd` and cannot participate recursively as an archived field. Newtype
mode is a transparent root adapter over the inner key's root codec and root
comparator.

# Ordering for native roots

Ordering for supported native roots is defined by RedbDber:

- signed and unsigned integers compare by numeric value: allocation-free
- `bool` compares `false` before `true`: allocation-free
- `char` compares by Unicode scalar value: allocation-free
- `String` and `str` compare their borrowed UTF-8 views lexicographically: zero-copy and allocation-free
- `[u8; N]` compares its borrowed bytes lexicographically: zero-copy and allocation-free

# Ordering for archived and composite types

Composite archived keys compare recursively without reconstructing their owned values.

The 'default' mirrors `Ord` over archived fields:

- sequences compare lexicographically by element, with the shorter sequence ordered first after an equal prefix
- fixed arrays compare lexicographically by element
- `Option<T>` orders `None` before `Some`, then compares the contained value
- tuples compare positionally
- structs compare fields in the declared ordering sequence
- enums compare variant declaration order first, then compare the selected variant's payload

Every nested component used by the structural comparator provides its own ordering.

# `Ord` is a black box

It would be nice if we could reuse an `Ord` trait implementation. However, `Ord` does not expose the field sequence or decision points used by the implementation, and it cannot be injected with archived-field access. It is a black box, and cannot be reused for here for incremental comparisons.

While we *could* use it by first deserializing and materalizing the entire object before calling `Ord`, it would defeat the purpose of this project.

# Ordering identity

The ordering identity describes comparison semantics.

It must change whenever a persistent ordering rule changes, including when:

- a comparison component is added or removed;
- comparison components are reordered;
- a field or variant name recorded by the schema changes;
- a nested type's ordering identity changes;
- enum variant declaration order changes;
- sequence, optional, tuple, field, or variant comparison semantics change;
- a native leaf's comparison policy changes.

Struct and enum type names are not part of ordering identity. Renaming a Rust type without changing its comparison structure does not affect compatibility.

Field and variant names are part of the identity because they preserve the meaning of a component when multiple have the same type. Their sequence is the actual comparison sequence.

The ordering schema names algorithms, not only shapes. For example, a sequence schema commits to lexicographic element comparison and shorter-prefix-first ordering. Changing that algorithm while retaining the same rendered schema is an incompatible format change.

# Ordering schema grammar

The ordering schema is rendered into a stable, injective grammar. Every
composite comparison shape occupies one balanced delimited group. Leaf tokens
and Rust identifiers are non-empty and may not contain grammar characters. The
shared payload grammar reserves `!`, `~`, `(`, `)`, `?`, `;`, `,`, `:`, `<`,
`>`, `[`, `]`, and `|`. The ordering ID envelope additionally reserves `{` and
`}`.

- a leaf is a project-owned comparison token, such as `u64`, `str`, or `unit`;
- a sequence is `(element)`;
- an optional value is `?(inner)`;
- a descending child is `~(inner)`;
- a positional group in complete declaration order is `(first,second)`, with
  `(only,)` for one element;
- a reordered or projected positional group records original source indices,
  such as `(1:u64,0:str)` or `(0:u64,2:str)`;
- named comparison fields form one `<...>` group containing `(name:schema)`
  entries in comparison order, separated by commas;
- enum variants are enclosed in `[]`, separated by `|`, and contain the variant
  name followed by the payload schema.

The empty identities remain distinct:

| Declared shape | Schema shape | Render |
| --- | --- | --- |
| unit or empty named struct, or an empty named variant, such as `struct S;`, `struct S {}`, or `A {}` | `Fields(&[])` | `<>` |
| native `()` or a unit variant, such as `A` | `Leaf("unit")` | `unit` |
| zero-field unnamed struct or variant, such as `struct S();` or `A()` | `Tuple(&[])` | `()` |
| enum with no variants | `Variants(&[])` | `[]` |

The derive preserves declaration shape. Unit and empty named structs use
`Fields(&[])`, unit variants use `Leaf("unit")`, and zero-field unnamed
structs and variants use `Tuple(&[])`. This makes `struct S;` distinct from
`struct S();`, and `A` distinct from `A()`.

The tuple floor covers arities one through twelve, including `(T,)`, in nested
archived positions. Tuple ordering identity requires only that each element is
`Orderable`; archived positional comparison separately requires each element to
provide `ArchivedOrd`. Bare tuples implement neither `Storable` nor `KeyOrd`,
so they cannot be root keys; derived tuple-struct keys remain supported. Root
tuple ordering remains deferred with the framed root storage encoding it would
require.

Leaf tokens identify comparison semantics rather than Rust type names. Types
that use the same comparison may therefore share an ordering token even when
their storage identities differ. For example, both `String` and `str` use
`str`.

A type combining nested sequences, optionals, tuples, structs, and enums might
be:

```rust
struct DispatchKey {
    tenant: u64,
    state: JobState,
    fallback: Option<(u64, String)>,
    history: Vec<ScheduledJob>,
}
```

When compared in that field order, its schema is:

```text
<(tenant:u64),(state:[Pending:unit|Scheduled:<(time:u64)>|Named:<(name:str)>]),(fallback:?((u64,str))),(history:(<(time:u64),(other:str)>))>
```
