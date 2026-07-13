RedbDber storage and encoding design

# redb storage behavior

The redb `Value` trait is required for both keys and values. `Value` provides:

- `as_bytes`    - conversion from an input value to bytes
- `from_bytes`  - conversion from stored bytes to a returned value
- `type_name`   - a persistent type name used to validate table compatibility
* `fixed_width` - an optional fixed width

Every logical column is presented to redb as opaque bytes and stored bytes are returned from redb unchanged. The logical storage layer performs encoding, validation, borrowing, and owned reconstruction where failures can be returned. 

This prevents redb from eagerly producing an owned logical value when a record is read. 

While redb owns the bytes and their guard lifetime; the logical layer allows the user to decide whether the caller needs a borrowed view or an owned value.

Additionally, `Value`'s `as_bytes` and `from_bytes` cannot return codec errors, so we can offer a safer (optional) API. However, it's a bit moot because the `Key` trait's `compare` function also returns no errors, so we are forced to panic there on decoding errors. So safe operation must be enforced by the logical contract.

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
Partial access means that unused fields do not need to be deserialized, allocated, or materialized after validation. This allows us to bypass expensive access when not required.

# Library storage implementation

`Storable` defines the root storage contract for one logical column type. It owns:

- `STORAGE_SCHEMA` - the persistent storage schema
- `Input`          - the input accepted by writes
- `View`           - the borrowed or by-value view returned from stored bytes
- `Owned`          - the owned value produced from that view
- `Bytes`          - the encoded byte representation supplied to redb
- `fixed_width`    - the optional fixed width
- functions for conversion between those representations
  - `view` validates and exposes the stored representation without constructing the
  owned logical value
  - `to_owned` materializes the owned logical value from that view

These representations are separate because they need not be the same type: 
- A string write may accept an owned string or a string slice, while both forms read as a borrowed string slice and materialize as an owned string. 
- A native scalar reads by value, while an archived payload reads as a borrowed archived reference.

`Storable` applies only to a standalone stored root. A type that may occur inside an archived root does not need to be independently storable.
 
However, types *anywhere* in the archived graph must implement `RkyvAdmitted`. This proves that the archived root and every archived object reachable from it require only byte alignment under the pinned rkyv configuration. This makes direct access independent of the address at which redb returns the stored byte slice.

# Write behavior is not zero-copy

Writes cannot be zero-copy because redb copies inserted bytes into its own pages, and archived values must first serialize into a separate buffer; avoiding that copy would require a reserve-based write path with the exact serialized length known up front.

# Native storage formats

Project-owned encodings are used for 'native' types rather than redb's or rkyv's implementation. Redb's are owned, and rkyv's are more complex. This keeps reads borrowed and makes the persistent byte format explicit.

redb implements `Value` for a handful of rust types including both `String` and `&str`. If we were to rely on redb's implementation for these types, guarenting zero-copy reads would be impossible as `from_bytes` allocates and returns the owned version stored.

Instead, eith may serve both an owned type and its borrowed counterpart: `String` and `str` both use UTF-8 bytes, both read as a borrowed string slice, and both materialize as `String`.

`Storable` is implemented for a selection of types that roughly matches redb's `Value` implementations:
- `u8`, `u16`, `u32`, `u64`, and `u128`
- `i8`, `i16`, `i32`, `i64`, and `i128`
- `bool`
- `char`
- `()`
- `String` and `str`
- `[u8; N]` fixed byte arrays
- `f32` and `f64`

All of these(except floats) are also usable as a key. These implementations are mostly the same as redb's implementation. 

# Nominal newtypes with transparent encoding

`#[redbdber::value(newtype)]` defines a nominal root wrapper around exactly one
owned `Storable` field. The wrapper reuses the inner type's byte encoding,
borrowed view, owned conversion, and fixed width. The wrapper itself is not
archived as the root representation.

Its storage identity remains nominal. The wrapper's stable Rust identifier wraps
the inner storage schema:

```text
!name(inner)
```

For example:

```rust
#[redbdber::value(newtype)]
struct UserId(u64);

#[redbdber::value(newtype)]
struct OrderId(u64);
```

Both types use the same bytes as `u64`, but their storage schemas are distinct:

```text
!UserId(u64)
!OrderId(u64)
```

Renaming either wrapper is therefore a persistent storage-schema change. This is
an intentional exception to structurally derived structs and enums, whose Rust
type names are not part of storage identity. The newtype's sole field name and
Rust memory layout are not part of the identity.

`#[redbdber::key(newtype)]` applies the same nominal storage behavior and
delegates ordering to the inner key. Its `ORDER_ID` is the inner key's
`ORDER_ID`, because the wrapper does not alter comparison semantics. Two key
newtypes around the same inner key therefore share an ordering identity but
remain different persistent key types through their nominal `STORAGE_ID`.

# Archived storage

Custom types implement rkyv's feature set to satisfy `Storable`. 

Admission is a compile-time property; validation of the actual bytes remains a runtime property. Neither replaces the other.

The rkyv serializer configuration is part of the persistent encoding contract. Changing endianness, pointer width, or alignment mode is breaks any existing storage.

# Storage identity

`STORAGE_ID` encodes exactly what is stored. For a structural archived value it
includes every stored field in declaration shape, including fields excluded
from comparison with `payload`. Comparison precedence and descending direction
also leave storage identity unchanged. Ordering annotations are not storage
annotations and do not alter encoding or `STORAGE_ID`.

The storage identity of a type must be stable and any changes must be detected:

* Generated at compile time from the payload’s declared persistent structure and recursively from every type reached through its fields..
  * It is not versioned or manually named. Structural root identities do not contain Rust type names; nominal newtypes deliberately contain their wrapper identifier.
  * It schema, not Rust memory layout. It must not depend on field offsets, padding, enum layout, compiler version, target architecture, or any other toolchain-specific detail. This makes the identity deterministic across toolchains: the same declared schema under the same encoding must produce the same storage identity wherever the library is built.
  * This is a persistent format: once stored we cannot change how they are generated. This commits the project to the algorithm that produced it.
* The derived identity must change whenever the schema is added to, removed from, reordered, or structurally changed, including when that change occurs in any nested type reached through fields.
* Stored as part of its `type_name`.
* Changes cannot be detected at compile time, so they will be detected and returned as errors on database open.

Structurally derived struct and enum type names are *not* present. Renaming one
does not change compatibility. A nominal newtype is the deliberate exception:
renaming its wrapper changes storage identity.

Named fields, variant names, and their order *are* present. They preserve logical meaning when two components have the same representation. Their order is declaration order, not alphabetical order.

# Storage schema grammar

The structural schema is rendered into a stable, injective grammar. Every
composite shape occupies one balanced delimited group. Leaf tokens and Rust
identifiers are non-empty and may not contain grammar characters. The payload
grammar reserves `!`, `(`, `)`, `?`, `;`, `,`, `:`, `<`, `>`, `[`, `]`, and
`|`. The storage ID envelope additionally reserves `{` and `}`.

- a leaf is its project-owned structural token, such as `u64`, `bool`, or
  `string`;
- a nominal newtype is `!name(inner)`;
- a list is `(element)`;
- an optional value is `?(inner)`;
- a fixed array is `(element;length)`;
- a tuple is `(first,second)`, with `(only,)` for a one-element tuple;
- named fields form one `<...>` group containing `(name:schema)` entries in
  declaration order, separated by commas;
- enum variants are enclosed in `[]`, separated by `|`, and contain the variant
  name followed by the payload schema.

The empty identities remain distinct:

| Declared shape | Schema shape | Render |
| --- | --- | --- |
| unit or empty named struct, or an empty named variant, such as `struct S;`, `struct S {}`, or `A {}` | `Fields(&[])` | `<>` |
| native `()` or a unit variant, such as `A` | `Leaf("unit")` | `unit` |
| zero-field unnamed struct or variant, such as `struct S();` or `A()` | `Tuple(&[])` | `()` |
| enum with no variants | `Variants(&[])` | `[]` |

The derive preserves the distinction between unit syntax and zero-field unnamed
syntax. `struct S;` therefore has the field-set identity `<>`, while
`struct S();` has the tuple identity `()`. Likewise, `A` has payload `unit` and
`A()` has payload `()`.

The tuple floor admits arities one through twelve, including `(T,)`, only for
nested archived positions. It deliberately has no arity-zero floor impl because
native `()` already owns the unit identity and zero-field unnamed declaration
shapes are emitted directly by the derive. Bare tuples do not implement
`Storable` and cannot be used directly as key or value columns. This restriction
applies to bare Rust tuple types, not tuple structs generated as archived roots.
Root tuple support is deferred because variable-width elements require a
project-owned framed encoding and a root identity distinct from the
archived-field tuple shape.

For example:

```rust
struct MyStruct {
    time: u64,
    other: String,
}
```

has the structural schema:

```text
<(time:u64),(other:string)>
```

and:

```rust
struct Mine {
    name: String,
    my_struct: MyStruct,
}
```

has:

```text
<(name:string),(my_struct:<(time:u64),(other:string)>)>
```

# redb feature incompatibility

Because redb receives opaque bytes rather than logical values, APIs that operate inside redb on decoded values require a logical adapter.

* Predicate-style APIs need an adapter before they can be exposed as logical predicates. The engine gives predicates raw bytes, so the logical layer must decode and handle any error before calling user code.
*  Reserve-style inserts are not part of the normal logical-value API. A byte-level reserve path could be added later, but it would expose raw mutable bytes and inherit the exact-length and placeholder-insert constraints of that style of API.

# Storable limits

If redb has a limit to value size, we should make that a const functionality of the `Storable` trait for upstream transaction limits. 

`type_name`'s limit is `u32::MAX`, and because it's only used on open, large names are not an impactful issue.
