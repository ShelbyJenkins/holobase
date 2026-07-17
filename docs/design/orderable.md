RedbDber ordering design

# redb ordering behavior

The redb `Key` trait is required for ordinary-table keys, multimap keys, and multimap members.

```rust
fn compare(data1: &[u8], data2: &[u8]) -> Ordering;
```

Comparator *equality is identity*. Different encoded bytes may represent the same key or member when comparison returns `Equal`, including when the bytes differ only in fields marked `#[redbdber(payload)]`. Therefore, a comparator must return `Equal` only for the same logical member. *Duplicates are not allowed*; if two types compare equal, redb treats them as the same type. 

Ordinary tables and multimap tables apply this rule differently:

* `BTreeMap<K, V>` equivalent tables: Duplicate values are allowed for disparate keys.
* `BTreeMap<K, BTreeSet<V>>` equivalent 'multimap' tables: values must implement the `Key` trait and values cannot appear more than once under the same key.

`Key::compare` has no error channel. Invalid key bytes therefore cannot be reported as an ordinary codec error during comparison. Validation or decoding failure is treated as an invariant violation and causes comparison to panic.

# Zero-copy archived comparison and short-circuiting

A conventional encoded key must usually be fully deserialized before its Rust `Ord` implementation can run. This is costly because ordering is hot-path work: lookups, inserts, removals, range scans, cursor movement, and tree maintenance may compare a key many times during one logical operation. A lot of those bytes moved around might never even be used for actual ordering operations.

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

`Storable` is the standalone root contract. It owns the root schema, codec, validated or decoded view, owned reconstruction, and `cmp_view` comparator.

`ArchivedOrd` defines comparison for a value embedded inside an rkyv archive. Generated structural comparison calls it recursively only for participating children.

`RkyvAdmitted` owns archived placement admission and the complete nested schema. Every archived field requires admission, including payload fields. A field used only as payload does not need `ArchivedOrd`.

`#[redbdber(admitted)]` provides this admission-only role for a nested type without making it a standalone root or generating archived comparison. Such a type can appear as payload, but it cannot participate in structural comparison unless it separately provides `ArchivedOrd`.

The internal `ValueBytes` adapter presents every `Storable` column to redb as opaque bytes and implements both redb's `Value` and `Key` traits. Its key comparator constructs both root views and delegates to `Storable::cmp_view`.

Root and archived-field comparison remain distinct even for simple types. A `u64` standalone root is decoded from RedbDber's little-endian root encoding before comparison. The same `u64` inside an archive is compared through rkyv's archived scalar representation.

# Root newtypes

A `#[redbdber(newtype)]` root is a module-scope, one-field nominal wrapper around an owned `Storable` root. It delegates encoding, fixed width, view construction, owned reconstruction, and root comparison to the inner type.

The unified schema wraps the inner schema with the wrapper's definition-qualified name. Two newtypes around the same inner root therefore compare the same way and use the same bytes, but remain distinct logical column types. Renaming the wrapper or moving its definition to another module changes its schema identity; a re-export does not.

Newtype mode does not produce `RkyvAdmitted` or `ArchivedOrd` for the wrapper. It is a transparent standalone root adapter and accepts no ordering or payload helpers.

# Ordering for native roots

Ordering for supported native roots is defined by RedbDber:

- signed and unsigned fixed-width integers, including their supported `NonZero` forms, compare by numeric value;
- `f32` and `f64` use Rust's `total_cmp`, including NaNs, signed zero, and infinities;
- `bool` compares `false` before `true`;
- `char` compares by Unicode scalar value;
- `String` and `str` compare their borrowed UTF-8 views lexicographically;
- `Vec<u8>`, `[u8]`, and `[u8; N]` compare their borrowed bytes lexicographically;
- unit has one logical value, so every valid unit representation compares equal.

These root comparisons are allocation-free. The supported fixed-width integer set excludes pointer-width integers.

# Ordering for archived and composite types

Composite archived values compare recursively without reconstructing their owned values. Comparison stops at the first unequal participating component.

Local precedence defaults to declaration order(mirroring `Ord`) after payload fields are excluded. Numeric `#[redbdber(<position>)]` helpers select an exhaustive permutation within one sibling group, with position zero most significant. Struct fields, enum variants, and each variant's fields are independent groups. A payload field consumes no position and cannot also be positioned.

The recursive rules are:

- sequences compare lexicographically, with the shorter sequence ordered first after an equal prefix;
- fixed arrays compare lexicographically by element;
- `Option<T>` orders `None` before `Some`, then compares the contained value;
- tuples of supported arities compare positionally;
- `Result<T, E>` orders `Ok` before `Err`, then compares the selected payload;
- `Box<T>` compares its pointee;
- `PhantomData<T>` values compare equal;
- structs compare participating fields in resolved local order;
- enums compare variants in resolved local order, then participating fields within the selected variant.

Every nested component used by the structural comparator provides its own ordering.

# Payload fields

`#[redbdber(payload)]` marks one stored field occurrence as excluded from its enclosing comparison. It does not remove the field from encoding, admission, validation, reconstruction, or the logical schema.

A struct with no participating fields compares equal for every valid stored representation. Within an enum variant, differences confined to payload fields also compare equal, but the enum's variant order still participates. Payload status is therefore part of the logical type contract, not an optimization hint.

Payload remains in the unified schema in every column role, including ordinary values that redb never compares. Marking or unmarking a payload field changes schema identity.

# `Ord` is a black box

It would be nice if we could reuse an `Ord` trait implementation. However, `Ord` does not expose the field sequence or decision points used by the implementation, and it cannot be injected with archived-field access. It is a black box, and cannot be reused for here for incremental comparisons.

While we *could* use it by first deserializing and materalizing the entire object before calling `Ord`, it would defeat the purpose of this project.

# Persistent compatibility

There is no separate storage identity or ordering identity. `Storable::SCHEMA` describes the complete logical column, and its rendering is wrapped once as `{SCHEMA_ID:...}` for ordinary values, ordinary-table keys, multimap keys, and multimap members. 
 
For structural types, the schema records complete stored structure in declaration order, field and variant names, payload markers, non-default resolved precedence, and nested schemas while omitting structural type names. 
 
A nominal newtype instead records its definition-qualified name and inner root schema. Non-default precedence annotates child occurrences without reordering the stored shape, and explicit positions that reproduce declaration order are canonicalized away.

Schema-recorded changes propagate recursively, including metadata nested beneath payload occurrences, and cause an incompatible typed table to be rejected on open. 

The schema is not the entire persistent format: native comparison policies, sequence and container algorithms, and other global comparator rules may change behavior without changing its rendering. Existing ordered data must be migrated and the database-format contract advanced before any such rule changes.
