Holobase rkyv admission design

# Purpose

redb returns the bytes that were stored, but does not guarantee the address at
which a value will be read. The same bytes may therefore appear at different
byte offsets across reads.

The direct rkyv path requires reads to be independent of that placement. An
admitted archived value must be readable from any byte address supported by the
storage engine.

This is stronger than memory safety. rkyv's validating access already rejects an
unsafe read. Admission instead prevents valid bytes from succeeding at one
address and failing at another because of alignment.

# Placement requirement

Every archived object reachable from a stored root must require alignment 1.

The pinned rkyv `unaligned` configuration is necessary, but a root alignment
check alone is not sufficient. A container header may require alignment 1 while
its elements are stored elsewhere in the archive and require stronger
alignment.

For example:

```rust
struct Queue {
    jobs: Vec<Job>,
}
```

Checking the archived `Queue` covers the inline `Vec<Job>` header. It does not
by itself cover the out-of-line archived `Job` values.

The rkyv endianness, pointer width, and unaligned settings are part of the
persistent encoding contract. Changing them is incompatible with existing
stored data.

# Admission contract

Admission is distributed across the archived type graph:

- Every admitted type proves that its archived root requires alignment 1.
- A root alignment check also covers every object stored inline within that
  root, because a containing type cannot have weaker alignment than an inline
  member.
- A container that reaches out-of-line data requires each reachable element,
  key, value, or target type to be admitted separately.
- User-defined structs and enums require admission for every field and variant
  payload type.

Together, the local root checks and recursive membership requirements prove that
every reachable archived object requires only byte alignment.

# Admission roles

`RkyvAdmitted` is the marker for this guarantee. An implementation
asserts that the archived root and every reachable archived object satisfy the
placement requirement under Holobase's pinned rkyv configuration.

`assert_storable` is the compile-time gate. It checks the archived root alignment
and evaluates the type's recursive structure check.

The attribute macro provides the normal user-facing archived path:

- `#[holobase]` admits a struct or an enum and provides its storage and ordering.
  A type that only occurs inside other types uses the same attribute.
- `#[holobase(newtype)]` admits a struct with one field and delegates storage and
  ordering to that field. The newtype has an archived form of its own, so that it
  can also be a field.

The macro names every field and variant payload in the structure check, so the
claim does not depend on the author of the type.

A parent requires admission from its children but never implements admission for
them. Each type owns its own implementation, so trait coherence prevents
conflicting registrations across crates.

# Derived layout checks

A derived type emits an eager admission witness at its definition. Invalid
archived alignment therefore fails during compilation rather than only when the
type is first read.

Derived structs also check that the archived struct size equals the sum of its
archived field sizes. With alignment 1 there is no padding, so a mismatch means
the archived layout no longer corresponds to the declared field structure.
Enums are checked against the size of their tag and the fields of their largest
variant.

# Foreign type floor

Types owned by other crates cannot use Holobase's attributes. The runtime library
therefore provides a small audited floor for supported foreign types:

- integer and floating-point scalars, and nonzero integers;
- `bool`, `char`, `()`, `String`, and `PhantomData<T>`;
- `Vec<T>`, `Option<T>`, `Box<T>`, and `Result<T, E>`;
- fixed arrays;
- tuples with one through twelve elements.

Generic containers require admission for their contained types. All of these
types can also be stored as roots, with the encoding described in
[storable.md](storable.md).

Each foreign admission is an audit claim. Concrete witnesses verify leaf roots
and container headers where one representative instantiation proves the generic
header layout. Arrays and tuples do not use representative witnesses because
their archived alignment depends on their element types; the element admission
requirements are the relevant proof.

Types involving sharing, references, raw pointers, synchronization, or interior
mutability are not admitted without a separate archived-layout audit.

# Why admission is distributed

Stable Rust cannot generically inspect a type and enumerate the out-of-line types
reachable from its archived representation. Each container exposes different
relationships: a vector has an element type, a map has key and value types, and a
pointer has a target type.

The derive macro can inspect a user-defined field type, but it cannot open foreign
type definitions or recursively inspect types from another crate. It can only
emit trait requirements and let trait resolution connect independently defined
types.

A blanket implementation cannot replace the foreign floor. Stable Rust has no
specialization for excluding containers, and trait bounds cannot be conditioned
on a compile-time alignment expression. Explicit audited base cases are
therefore part of the compile-time design.

# Rejected shapes

The derived rkyv path accepts one concrete archived shape. It rejects:

- unions, tuple structs, and enums without variants;
- lifetime, type, and const parameters on the admitted user type;
- variants with named fields or with more than twelve fields;
- enums with more than 256 variants, because the stored tag is one byte;
- explicit discriminants and `#[repr(...)]` on enums;
- `#[repr(align(...))]` and `#[repr(packed)]` on structs;
- custom `#[rkyv(...)]` attributes on the type, variants, or fields;
- conditional attributes on the type, variants, or fields.

A newtype may be a tuple struct, because it has only one field.

Custom rkyv attributes and layout overrides can change the archived layout
without being represented by the schema or the admission proof. Conditional
members would make the stored shape depend on how the program was built.

Concrete uses of generic containers remain supported. A field of type `Vec<Job>`
is concrete even though `Vec<T>` is generic.

Recursive archived graphs are not supported by this admission model. Their
membership requirements form a trait-resolution cycle and fail closed when the
type is admitted as a stored root or nested member.

# Runtime validation

Admission proves placement independence, not byte validity. Reads still use
rkyv's validating access. A field of a record is validated when it is read, and a
comparison checks only what it reads.

Runtime validation detects malformed or incompatible bytes, including truncated
archives, invalid relative pointers, invalid enum tags, and invalid archived
string data. Such bytes cause a panic. The schema separately detects persistent
mismatches when a table is opened.

# Considered alternative: aligned copy

A runtime alternative is to copy stored bytes into an aligned buffer before
validation. This removes the admission marker and foreign floor because the
reader controls the archive's base alignment.

A hybrid implementation could attempt direct access first and copy only after an
alignment failure. This keeps the common case fast, but changes the read API: a
view may borrow either redb's bytes or an owned buffer, so it cannot remain a
simple borrowed archived reference. Keys with stronger alignment could also copy
on every comparison.

The compile-time admission design is preferred because it preserves a direct
borrowed view and turns placement-dependent reads into compile errors rather than
runtime copies.

# Deferred design

The following work is outside the current admission design:

- audited support for additional containers such as maps and sets

# Outstanding questions

## Design decisions to make

- Whether direct self-reference should produce a targeted macro diagnostic or
  continue to fail through the trait-resolution cycle.
