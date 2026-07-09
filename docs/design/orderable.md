# RedbDber ordering design

# redb ordering behavior

The redb `Key` trait and it's `compare` function is required for keys (and values in multimap tables). Comparator equality *is* identity. If two types compare equal, redb treats them as the same type. Therefore, *Duplicate keys are never allowed*.

Values have a slightly different rule.

* `BTreeMap<K, V>` equivalent tables: Duplicate values are allowed for disparate keys.
* `BTreeMap<K, BTreeSet<V>>` equivalent 'multimap' tables: values must implement the `Key` trait.
  * Duplicate values within a key are not allowed.
  * Duplicate values are allowed for disparate keys.

The `Key` trait requires implementation of this function. 

```rust
fn compare(data1: &[u8], data2: &[u8]) -> Ordering;
```

This does not return an error, so deserialization errors must panic.

# Improving ordering with zero-copy and incremental deserialization

Typical encoding methods like serde_json and the standard `Ord` implementation require full payload deserialization. This is costly, and ordering is hot-path work; Lookups, inserts, range scans, cursor movement, and tree rebalancing all compare keys. A single logical operation triggers many deserializations, and a lot of those bytes moved around might never even be used for actual ordering operation.

rkyv's archived views are zero-copy, *and* allow partial access without full deserialization.

```rust
struct ScheduledJob {
  time: u64, // tiny
  other: String, // huge
}

// Example - actual API will differ
fn example_archived_compare(
    a: &Archived<ScheduledJob>,
    b: &Archived<ScheduledJob>,
) -> Ordering {
    match a.time.cmp(&b.time) { 
        Ordering::Equal => a.other.cmp(&b.other), // Only deserialize if required
        ordering => ordering,
    }
}
```

> A benchmark of this showed significant improvement - add benchmark link here.
 
# Library ordering implementation

The `Orderable` trait will satisfy redb's `Key` trait and be used for it's `compare` function.

Ordering must guarantee totality, determinism, and equality only for **identical** objects.

Changes in order cause changes in database behavior: Lookups, ranges, removes, inserts, and iteration ordering can become wrong.

Therefore, the ordering identity of a type must be stable and any changes must be detected:
* Stored as part of it's `type_name`.
* Changes cannot be detected at compile time, so they will be detected and returned as errors on database open.

This includes nested types - if type `Bar` changes its order, than `Foo(Bar)` also changes it's order.

So all nested types must *also* implement `Orderable`.

Orderable: declares the persistent comparison identity for a type.

RootOrderable: defines how redb compares that type when it is used as a root.

ArchivedFieldOrd: defines how to compare that type when it appears inside an archived rkyv payload.

## Ordering for native types

For natively supported types, ordering is defined in this library.

* str, String, [u8], and Vec<u8> compare the stored byte slices directly, so key comparison is zero-copy and allocation-free.

* integers, bools and chars are decoded and numeric values compared. This comparison is allocation-free, but it is not zero-copy.

Native newtypes inherit storage and ordering from their native representation.

## Ordering for encoded types

`Orderable` has a default implementation that mirrors `Ord` and a manually defined implementation that the user can implement.

This calls deserialize and `cmp` incrementally until ordering is discovered.

It would be nice if we could reuse an `Ord` trait implementation, but `Ord` is a black box: the deserialize operation cannot be injected within it nor can ordering be extracted.

## Ordering Identity

Field names must be listed to record the ordering. 

This means changing field names breaks ordering.

Field names are a common separated list seperated by `,`. Containers that nest types are wrapped in `(<nested list>)`.





 