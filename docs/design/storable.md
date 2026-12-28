Holobase storage and encoding design

# redb storage behavior

The redb `Value` trait is required for both keys and values. `Value` provides:

- `as_bytes`    - conversion from an input value to bytes
- `from_bytes`  - conversion from stored bytes to a returned value
- `type_name`   - a persistent type name used to validate table compatibility
* `fixed_width` - an optional fixed width

Every logical column is presented to redb as opaque bytes and stored bytes are returned from redb unchanged. The logical storage layer performs encoding, validation, borrowing, and owned reconstruction where failures can be returned. 

This prevents redb from eagerly producing an owned logical value when a record is read. 

While redb owns the bytes and their guard lifetime, the logical layer allows the user to decide whether the caller needs a borrowed view or an owned value.

Additionally, `Value`'s `as_bytes` and `from_bytes` cannot return errors. The logical layer encodes a value before passing it to redb, so a value that is too large is returned as an error. Malformed stored bytes cause a panic. They have to in the `Key` trait's `compare` function, which cannot return errors, and reads follow the same rule.

# Performance with zero-copy and incremental access

A `Value` implementation is zero-copy only when `from_bytes` returns a borrowed view *that can read the stored bytes*, such as `&[u8]` or `&str`. 

A custom type like `MyStruct` cannot be borrowed directly from bytes, so it must be reconstructed through expensive non-zero-copy deserialization.

rkyv's archived views are zero-copy, *and* allow partial access without reconstructing the full value.

```rust
struct MyStruct {
  time: u64, // tiny
  other: String, // huge
}

fn read_time(
    a: &Archived<MyStruct>,
) -> u64 {
    a.time
}


fn borrow_str(
    a: &Archived<MyStruct>,
) -> &str {
    a.other
}
```
Partial access means that unused fields are not validated, deserialized, allocated, or materialized. This allows us to bypass expensive access when not required.

# Library storage implementation

`Storable` defines the root storage contract for one logical column type. It owns:

- `SCHEMA`      - the persistent schema
- `Input`       - the input accepted by writes
- `View`        - the borrowed or by-value view returned from stored bytes
- `Owned`       - the owned value produced from that view
- `Bytes`       - the encoded byte representation supplied to redb
- `FieldView`   - what the view of a record returns for a field of this type
- `FIXED_WIDTH` - the optional fixed width
- functions for conversion between those representations
  - `view` exposes the stored representation without constructing the owned logical value
  - `to_owned` materializes the owned logical value from that view

These representations are separate because they need not be the same type:
- A string write accepts a string slice, reads as a borrowed string slice, and materializes as an owned string.
- A native scalar reads by value.
- A struct reads as a view with one function for each field. The function checks and returns that field and no other.
- An enum is checked as a whole and reads as a borrowed archived reference.

Every type inside a stored type must be `Storable` too: the type of each field, the values of each enum variant, and the elements of a container.
 
`Storable` includes `RkyvAdmitted`, so types *anywhere* in the archived graph implement it. This proves that the archived root and every archived object reachable from it require only byte alignment under the pinned rkyv configuration. This makes direct access independent of the address at which redb returns the stored byte slice.

# Write behavior is not zero-copy

Writes cannot be zero-copy because redb copies inserted bytes into its own pages, and archived values must first serialize into a separate buffer; avoiding that copy would require a reserve-based write path with the exact serialized length known up front.

# Newtypes

`#[holobase(newtype)]` goes on a struct with exactly one field. The newtype is stored exactly like that field, with the same bytes, schema, fixed width, and order.

```rust
#[holobase(newtype)]
struct UserId(u64);

#[holobase(newtype)]
struct OrderId(u64);
```

Both are stored as a `u64`. The difference between them exists only in Rust. Renaming a newtype, or replacing a `u64` with one, does not affect stored data.

A newtype is read as itself, never as the type inside it. Reading one therefore copies its content.

# Native storage

The supported standard-library types have their own root encoding, which does not use rkyv. Numbers are stored as little-endian bytes and text as its UTF-8 bytes.

A list, an array, or a tuple is stored as the encodings of its elements, one after the other. An element of a variable-width type is preceded by its length. An element of a fixed-width type is not, so an array or a tuple of fixed-width elements has a fixed width itself. redb stores no offsets for such a column.

A list does not store its number of elements. A list of elements that take no bytes, such as `Vec<()>`, therefore cannot be a key or an index key.

This encoding is used only when the type is the whole key, value, or index key. The same type inside a struct or an enum is part of the rkyv archive. The two encodings can differ, but they must order values identically.

# Archived storage

Structs and enums are stored as rkyv archives. Their fields have no meaning apart from the archived layout.

Admission is a compile-time property; validation of the actual bytes remains a runtime property. Neither replaces the other.

The rkyv serializer configuration is part of the persistent encoding contract. Changing endianness, pointer width, or alignment mode breaks any existing storage.

# Storage identity

The schema is the storage identity. It is defined in [schema.md](schema.md) and includes every stored field in declaration order.

The storage identity of a type must be stable and any changes must be detected:

* Generated at compile time from the payload's declared persistent structure and recursively from every type reached through its fields.
  * It is not versioned or manually named. It does not contain the names of structs, enums, or newtypes.
  * It describes the schema, not Rust memory layout. It must not depend on field offsets, padding, enum layout, compiler version, target architecture, or any other toolchain-specific detail. This makes the identity deterministic across toolchains: the same declared schema under the same encoding must produce the same storage identity wherever the library is built.
  * This is a persistent format: once stored we cannot change how they are generated. This commits the project to the algorithm that produced it.
* The derived identity must change whenever the schema is added to, removed from, reordered, or structurally changed, including when that change occurs in any nested type reached through fields.
* Stored as part of its `type_name`.
* Changes cannot be detected at compile time, so they will be detected and returned as errors on database open.

The type names of structs, enums, and newtypes are *not* present. Renaming one
does not change compatibility.

Named fields, variant names, and their order *are* present. They preserve logical meaning when two components have the same representation. Their order is declaration order, not alphabetical order.

 
# redb feature incompatibility

Because redb receives opaque bytes rather than logical values, APIs that operate inside redb on decoded values require a logical adapter.

* Predicate-style APIs need an adapter before they can be exposed as logical predicates. The engine gives predicates raw bytes, so the logical layer must decode and handle any error before calling user code.
*  Reserve-style inserts are not part of the normal logical-value API. A byte-level reserve path could be added later, but it would expose raw mutable bytes and inherit the exact-length and placeholder-insert constraints of that style of API.

# Storable limits

If redb has a limit to value size, we should make that a const functionality of the `Storable` trait for upstream transaction limits. 

`type_name`'s limit is `u32::MAX`, and because it's only used on open, large names are not an impactful issue.
