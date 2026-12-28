Holobase ordering design

# redb ordering behavior

The redb `Key` trait is required for ordinary-table keys, multimap keys, and multimap members.

```rust
fn compare(data1: &[u8], data2: &[u8]) -> Ordering;
```

Comparator *equality is identity*. If two keys compare equal, redb treats them as the same key, even when their bytes differ. Therefore, a comparator must return `Equal` only for the same logical key or member. *Duplicates are not allowed*.

Ordinary tables and multimap tables apply this rule differently:

* `BTreeMap<K, V>` equivalent tables: Duplicate values are allowed for disparate keys.
* `BTreeMap<K, BTreeSet<V>>` equivalent 'multimap' tables: values must implement the `Key` trait and values cannot appear more than once under the same key.

`Key::compare` has no error channel. Invalid key bytes therefore cannot be reported as an ordinary codec error during comparison. Validation or decoding failure is treated as an invariant violation and causes comparison to panic.

Keys are not validated as a whole before they are compared. The comparator checks what it reads. Text is found with one unsafe call, which is made only after the header of the text was checked. The position it returns is then checked against the stored bytes.

# Zero-copy archived comparison and short-circuiting

A conventional encoded key must usually be fully deserialized before its Rust `Ord` implementation can run. This is costly because ordering is hot-path work: lookups, inserts, removals, range scans, cursor movement, and tree maintenance may compare a key many times during one logical operation. A lot of those bytes moved around might never even be used for actual ordering operations.

An rkyv archive can instead be compared through its archived form. The comparator walks fields in declaration order, checks each one when it reaches it, and stops as soon as the result is known. It does not deserialize either key into its owned Rust type.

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

# Ordering for archived and composite types

Composite archived values compare recursively without reconstructing their owned values. Comparison stops at the first unequal participating component.

Fields and variants compare in declaration order, mirroring a derived `Ord`. This applies to the fields of a struct, the variants of an enum, and the fields of each variant. To compare fields in another order, declare them in that order.

The recursive rules are:

- sequences compare lexicographically, with the shorter sequence ordered first after an equal prefix;
- fixed arrays compare lexicographically by element;
- `Option<T>` orders `None` before `Some`, then compares the contained value;
- tuples of supported arities compare positionally;
- `Result<T, E>` orders `Ok` before `Err`, then compares the selected payload;
- `Box<T>` compares its pointee;
- `PhantomData<T>` values compare equal;
- structs compare fields in declaration order;
- enums compare variants in declaration order, then the fields of the selected variant.

Every nested component used by the structural comparator provides its own ordering.

# Every field participates

A field cannot be excluded from comparison. redb treats equal keys as the same key, so a comparator that skipped a field would turn two different keys into one entry.

Data that should not take part in the order of a key belongs in the record.

# Ordering roles

Every stored type has an order. Any of them can be a primary key, an indexed field, or a member of a multimap table.

`Orderable` is separate from `Storable` because the two are needed in different places. Ordinary values are stored but never compared.

# Root newtypes

A `#[holobase(newtype)]` struct has exactly one field and compares like that field. It has the same bytes and the same schema, so two newtypes around the same type are the same column type to the database.

# `Ord` is a black box

It would be nice if we could reuse an `Ord` trait implementation. However, `Ord` does not expose the field sequence or decision points used by the implementation, and it cannot be injected with archived-field access. It is a black box, and cannot be reused for here for incremental comparisons.

While we *could* use it by first deserializing and materalizing the entire object before calling `Ord`, it would defeat the purpose of this project.

# Persistent compatibility

There is no separate storage identity or ordering identity. The schema describes the complete logical column. Comparison follows declaration order, so a schema that records declaration order covers both. What it records is defined in [schema.md](schema.md).

Changes propagate recursively and cause an incompatible typed table to be rejected on open.

The schema is not the entire persistent format: native comparison policies, sequence and container algorithms, and other global comparator rules may change behavior without changing its rendering. Existing ordered data must be migrated and the database-format contract advanced before any such rule changes.
