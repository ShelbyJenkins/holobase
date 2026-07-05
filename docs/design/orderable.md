# RedbDber ordering design

# redb ordering behavior

The redb `Key` trait and it's `compare` function is required for keys (and values in multimap tables). Comparator equality *is* identity. If two types compare equal, redb treats them as the same type. Therefore, *Duplicate keys are never allowed*.

Values have a slightly different rule.

* BTreeSet equivalent tables: Duplicate values are allowed.
* BTreeMap equivalent 'multimap' tables: values must implement the `Key` trait.
  * Duplicate values within a key are not allowed.
  * Duplicate values are allowed so long as they are not mapped to the same key.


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

## Ordering for native types

For natively supported types, ordering is defined in this library.

* str, String, [u8], and Vec<u8> compare the stored byte slices directly, so key comparison is zero-copy and allocation-free.

* integers, bools and chars are decoded and numeric values compared. This comparison is allocation-free, but it is not zero-copy.

Native newtypes inherit storage and ordering from their native representation.

## Ordering for encoded types

The `Orderable` trait will satisfy redb's `Key` trait and be used for it's `compare` function.

`Orderable` will generate a string/hash that records it's implementation for versioning.

Open question: Should a type that implements `Ord` satisfy `Orderable` - the compare function will fully deserialize and compare with `Ord`.
* This is much easier for users.
* It is not ideal for performance though.
* More complicated to code.
* Potential solution: Use `Ord` implementations to generate `Orderable` implementations using macros.
  * Very complicated. May worth raising in the far future.
* For current implementations we require `Orderable` to be implemented by hand.

Open question: Should `Orderable` implementations will be tied to a type + table pair - rather than just a type?
* It moves the responsibility for versioning to the table.
* Nice to have: `Orderable` as reusable, so multiple identical implementations are not required.









 
 


 