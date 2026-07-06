# RedbDber storage and encoding design

# redb storage behavior

The redb `Value` trait is required for both keys and values. 

This trait handles:
* conversion from type -> bytes via `as_bytes`.
* conversion from bytes -> type via `from_bytes`.
* setting the types name used to identify it within a table with `type_name`
  * Todo: Establish whether the engine bounds type-name length and what long identifiers cost. With this we can set a limit for length.
* setting the width of a fixed width type with `fixed_width`

Both `as_bytes` and `from_bytes` do not return an error, so deserialization errors must panic.

# Performance with zero-copy and incremental reads 

A `Value` implementation is zero-copy only when `from_bytes` returns a borrowed view *that can be read the stored bytes*, such as `&[u8]` or `&str`. 

A custom type like `MyStruct` cannot be borrowed directly from bytes, so it must be reconstructed through expensive non-zero-copy deserialization.

rkyv's archived views are zero-copy, *and* allow partial access without full deserialization.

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

This allows us to bypass expensive allocation and deserialization when not required.

 
# Library storage implementation

The `Storable` trait will satisfy redb's `Value` trait. Logical types will implement `Value` as raw bytes with `Storable` handling encoding and decoding.

Writes cannot be zero-copy because redb copies inserted bytes into its own pages, and archived values must first serialize into a separate buffer; avoiding that copy would require a reserve-based write path with the exact serialized length known up front.

Reads return a guard-bound read wrapper.
* It implements a `view` function that returns a borrowed view,
  * This is zero-copy *(except scalars)
  * Borrowed views remain tied to the guard’s lifetime.
* Or a `to_owned` function returns an owned version.


The `as_bytes` and `from_bytes` implementations have both a panicking and falliable form. Because `Orderable` requires a panicking form, we may consider using this for reads as well.

Therefore, the storage identity of a type must be stable and any changes must be detected:
* Generated at compile time from the declared structure.
* It is not versioned, manually named, or derived from Rust type names; The type names in the code can be renamed and still produce the same identity.
* Stored as part of it's `type_name`.
* Changes cannot be detected at compile time, so they will be detected and returned as errors on database open.

Storage identities are prefixed with `STORAGE_ID:`.

## Storage for native types

redb implements `Value` for a handful of rust types including both `String` and `&str` and `Vec<u8>` and `&[u8]`. If we were to rely on redb's implementation for these types, guarenting zero-copy reads would be impossible as `from_bytes` allocates and returns the owned version stored.

Instead, eith may serve both an owned type and its borrowed counterpart: `String` and `str` both use UTF-8 bytes, both read as a borrowed string slice, and both materialize as `String`.

`Storable` is implemented for a selection of types that roughly matches redb's `Value` implementations:
* `u8`, `u16`, `u32`, `u64`, and `u128`
* `bool`
* `char`
* `()`
* `String` and `str`
* `Vec<u8>` and `&[u8]`
* fixed byte arrays
* `f32` and `f64`

These mirror redb's implementation and require no dependencies. 


### Storage identity

The type itself is the storage identity because its byte representation is fixed by definition.

```text
STORAGE_ID:<type>
```

Example for `u8`:

```text
STORAGE_ID:u8
```

## Storage for newtypes

Newtypes over implemented types can implement `Storable` by delegating to the existing implementation with accessors to it's value or, if the inner value is public, by letting the default `self.0` be the accessor.


### Storage identity

The storage identity reports the inner native identity with a newtype marker. The marker distinguishes the wrapper from the bare inner type even when the bytes are identical.

```text
STORAGE_ID:<type>-newtype
```

Example for `MyType(u8)`:

```text
STORAGE_ID:u8-newtype
```

## Storage for encoded types

Custom types implement rkyv's feature set to satisfy `Storable`. 

### rkyv implementation

todo: copy over the minimal required details from rkyv.md doc

### Storage identity

The storage identity includes a fingerprint that identifies the serialized schema with an encoding marker. For now it's `rkyv` instead of `encoded` just for clarity.

```text
STORAGE_ID:<fingerprint>-rkyv
```

Example for a type whose fingerprint is `123a`:

```text
STORAGE_ID:123a-rkyv
```

The fingerprint is a truncated hash of the payload’s serialized schema. It is derived from the payload’s declared persistent structure and recursively from every type reached through its fields.
* A fingerprint describes schema, not Rust memory layout. It must not depend on field offsets, padding, enum layout, compiler version, target architecture, or any other toolchain-specific detail. This makes the identity deterministic across toolchains: the same declared schema under the same encoding must produce the same storage identity wherever the library is built.
* The fingerprinting scheme is part of the persistent format: once fingerprints are stored, the hash input, traversal order, truncation rule, normalization rules, and hash function cannot change silently. This remains true whether the algorithm is owned by RedbDber or supplied by a pinned dependency. The stored fingerprint commits the project to the algorithm that produced it.
* The fingerprint must change whenever an enum variant is added, removed, reordered, or structurally changed, including when that change occurs in any nested type reached through fields. Drift is detected, but not its cause.

todo:  Choose how to derive a deterministic structural fingerprint from the declared persistent schema. `type_hash` is closest to this model, but it is dormant and would need to be vendored because its algorithm becomes part of RedbDber’s persistent format once fingerprints are stored. `facet` can provide a maintained recursive shape graph, but adds another derive and still leaves RedbDber owning the hash walk, normalization rules, and truncation policy. The in-house route uses the existing attribute, which already enumerates stored fields and payload types, to emit a constant fingerprint that folds each local shape with each field type’s fingerprint through the trait system. Whichever route wins needs golden-fingerprint tests, a fixed policy for foreign types, and an explicit cycle rule for recursive structures.


## redb feature incompatibility

Because the engine is used as a byte store certain features are not available:

* Predicate-style APIs need an adapter before they can be exposed as logical predicates. The engine gives predicates raw bytes, so the logical layer must decode and handle any error before calling user code.
*  Reserve-style inserts are not part of the normal logical-value API. A byte-level reserve path could be added later, but it would expose raw mutable bytes and inherit the exact-length and placeholder-insert constraints of that style of API.
 

## Storable limits

If redb has a limit to value size, we should make that a const functionality of the `Storable` trait for upstream transaction limits. 

todo: Measure or
  document the engine's current limits so the boundary between storing a value as
  one record and paging it into a separate layer can be set on evidence rather
  than assumption.

 



 