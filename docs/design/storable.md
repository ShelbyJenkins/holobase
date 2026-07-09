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

Storable: defines how a root table value is converted to bytes, viewed from bytes, owned from that view, and identified for storage compatibility. Only this type needs to be implemented for a root type; it's child types do not need to implement it to be admitted.

RkyvAdmitted: declares that a type is safe to appear inside the direct rkyv archived graph and contributes its recursive storage schema. All types admitted require this trait.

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



## Storage for newtypes

Newtypes over implemented types can implement `Storable` by delegating to the existing implementation with accessors to it's value or, if the inner value is public, by letting the default `self.0` be the accessor.

## Storage for encoded types

Custom types implement rkyv's feature set to satisfy `Storable`. 

### rkyv implementation

todo: copy over the minimal required details from rkyv.md doc

## Storage identity

The storage identity of a type must be stable and any changes must be detected:
* Generated at compile time from the payload’s declared persistent structure and recursively from every type reached through its fields..
  * It is not versioned, manually named, or derived from Rust type names; The type names in the code can be renamed and still produce the same identity.
  * It schema, not Rust memory layout. It must not depend on field offsets, padding, enum layout, compiler version, target architecture, or any other toolchain-specific detail. This makes the identity deterministic across toolchains: the same declared schema under the same encoding must produce the same storage identity wherever the library is built.
  * This is a persistent format: once stored we cannot change how they are generated. This commits the project to the algorithm that produced it.
* The derived identity must change whenever the schema is added to, removed from, reordered, or structurally changed, including when that change occurs in any nested type reached through fields.
* Stored as part of it's `type_name`.
* Changes cannot be detected at compile time, so they will be detected and returned as errors on database open.

### Leafs

Sometimes refered to as native types. These are the types for which we implement 


Example for `u8`:

```text
u8
```

### Custom types

The storage identity includes the field names and their types in lexical order. 

```rust
struct MyStruct {
  time: u64,
  other: String,
}
```

```text
(time:u64),(other:string)
```

```rust
struct Mine {
  name: String,
  my_struct: MyStruct,
}
```

```text
(name:string),(my_struct:((time:u64),(other:string)))
```

### Newtypes

This is a special case that wraps a type around an existing implementation, either native or custom.

Note that unlike other custom types the name is actually important and meant to be stable because the name itself is semantically important for newtypes.

```text
<type(<storage-id>)>
```

Example for `MyType(u8)`:

```text
MyType(u8)
```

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

 



 










 