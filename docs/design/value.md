# RedbDber Logical Value Design

## Summary

The logical value layer treats the storage engine as a byte store. Every logical
value is stored through a single, doc-hidden wrapper whose storage representation
is always raw bytes. The logical type itself owns the encoding, the decoding, the
borrowed view type, the owned result type, and any fixed-width metadata.

The central decision is that the storage engine does not decide the logical
representation. It receives and returns bytes; the logical layer translates
between those bytes and logical Rust views. Because of this, every logical key
and value reports the same opaque type name to the engine. The engine sees only
bytes, and the table-definition layer is the source of truth for what those bytes
mean.

Reads are zero-copy where a view can borrow directly from the stored bytes:
string views, fixed byte-array views, and archived views. Scalar reads are
allocation-free but not reference-based, because a scalar must be decoded from
its stored form and returning the decoded value is the honest result. Writes are
never zero-copy, because the engine copies user-provided bytes into its pages.

Key ordering is a table-level decision: the ordering contract is the subject of
`key.md`, and the table schema that records a table's chosen order is the subject
of `table.md`. The compile-time admission rules and placement guarantees specific
to the archived (zero-copy) encoding are the subject of `rkyv.md`. This document
covers the value contract, the byte boundary, and the read and write model that
all logical values share.

## The byte-only storage boundary

The layer rests on a single decision: the storage engine is used purely as a byte
store, and the meaning of the bytes lives entirely above it. The engine already
provides the physical file format, the B-tree, transactions, crash recovery, and
concurrency; what it does *not* do, in this design, is choose how a logical value
is represented.

Mapping logical types onto the engine's own native value implementations, and
carving out a special case for archived types, was considered and rejected. It
would have split the design along an awkward seam. Serialized types would have
needed repeated per-type boilerplate to satisfy the engine's value contract.
Native and serialized values would have followed different representation rules.
The logical layer would have inherited the engine's own choices — for instance,
the engine reads an owned string where a borrowed string reference would not
allocate — and type identity would have come partly from the engine's internal
names and partly from the logical layer. A byte-only boundary avoids all of this
by giving the whole layer one representation contract for native values, byte
buffers, fixed arrays, and archived values alike.

## Three responsibilities, kept separate

The layer is built from three pieces, each owning exactly one responsibility. One
piece is the semantic contract: it defines how a logical type encodes, decodes,
views, and owns its bytes. A second piece is the engine boundary: the single
implementation of the engine's value contract, whose storage representation is
raw bytes. For a value used as a key, this piece is additionally parameterized by
the order a table supplies, so ordering enters at the table layer without disturbing
the byte-only boundary; the ordering contract is the subject of `key.md`, and the
table's side of `table.md`. A third piece is the guard-bound read wrapper, which
turns an engine access guard back into logical views and owned values while
keeping the borrowed data tied to the guard's lifetime.

Splitting these keeps the storage boundary narrow. Only the boundary piece ever
touches the engine's value trait, so the rest of the logical API stays centered
on the logical type. Widening or changing what the engine expects at its boundary
is contained to that one piece, and the semantic contract and the read wrapper do
not need to know the engine exists.

## The value contract's roles

The semantic contract separates three logical roles that are easy to conflate.
The owned role is the fully owned, self-contained result of materializing a
value. The view role is the allocation-free read result, which may be a borrow
into stored bytes or a decoded value but never allocates. The write-carrier role
is the byte-producing form used when writing, constrained so the engine can
consume it as a slice. A fixed-width hook reports a constant byte length when one
exists, so the engine can make table-layout decisions.

Each fallible operation — producing bytes, building a view, and converting a view
to an owned value — has a panicking companion that reports the failure with the
caller's location. The fallible forms exist for call sites where a decode failure
is a recoverable condition; the panicking forms exist for call sites where a
decode failure is a programming error rather than something to handle. Offering
both, rather than forcing one, lets each caller state which kind of situation it
is in.

The reason this contract lives in the logical type rather than in the engine is
ownership of the format. The type that defines the bytes is the type that defines
how to read them back, instead of inheriting the engine's per-type choices.

## Opaque engine type identity

The engine boundary always reports one constant type name for every logical value
and key. The name does not vary by payload type, codec, version, or parameter.
This is deliberate: at the engine's value layer there is nothing but a byte
boundary, so a per-type name there would be a false signal.

Format identity, schema versioning, migration, and namespace policy belong to
the table layer (`table.md`), not to the engine's type name. Two consequences
follow directly. First, opening a table with the wrong logical key or value
specification is a table-definition error that the table layer must catch; the
engine's type name cannot detect it, because every logical value looks the same
at that boundary. Second, even when a logical value's bytes happen to coincide
with the engine's own native encoding for some type, a RedbDber table is not
interchangeable with a natively opened one, because the reported type name
differs. RedbDber tables are meant to be opened through RedbDber, and the opaque
name is what enforces that.

## Reads

Reads are zero-copy for views that borrow directly from the stored bytes: string
views, fixed byte-array references, and archived views. For these, the view is a
genuine borrow into the bytes the guard holds, and it cannot outlive the guard.

Scalar reads are allocation-free but not zero-copy in the strict reference sense.
A scalar is stored in a fixed byte form and must be decoded on the way out, so its
view is the decoded value itself. This is the honest result. There is no sound
borrowed reference to lend into arbitrary stored bytes for a value that had to be
decoded, and manufacturing one would require a read-state cache whose only purpose
would be to hold a copied scalar so a reference to it could be handed back.
Returning the decoded value directly is simpler and truthful about what happened.

For the archived encoding a read performs a validation step and returns a borrowed
archived root on success, or a recoverable error on invalid bytes. The placement
guarantee that lets this borrow be safe regardless of where the engine put the
bytes is the whole subject of `rkyv.md`; from the value layer's perspective it is
one more borrowed, allocation-free view.

## Writes

The write path produces a byte carrier rather than a borrowed slice, because some
values already own borrowable bytes while others must produce temporary bytes.
For strings the carrier borrows the existing UTF-8 bytes; for a scalar it is a
small fixed array; for a fixed byte array it borrows the array; for an archived
value it is a freshly serialized aligned buffer. The carrier must stay alive until
the engine's insert has consumed the slice.

This is not write-side zero-copy, and the design says so plainly rather than
implying otherwise. Even when the carrier borrows existing bytes, the engine
copies those bytes into its own storage. For archived values, serialization also
produces a separate buffer before the engine copies that buffer into a page.

Write-side zero-copy is not implemented because the engine, at the version this
design targets, does not expose a raw uninitialized page reservation. A
reserve-based path would still not remove the page copy, and it would require
knowing the exact serialized length up front. For the archived encoding the exact
length is data-dependent and normally known only after serialization, so a
reserve-based path would need either a measuring pre-pass, which doubles traversal
work, or an envelope format, which would make the stored bytes no longer be
exactly the serialized buffer and would complicate reads. The write policy is
therefore ordinary serialize-then-insert, and public-facing notes state the
distinction directly: reads may be zero-copy; writes are not. This is revisited
only if the engine later exposes true raw reservation, or if a specific
large-value peak-memory problem justifies a more complex path.

## The borrowed / owned shared-format pair

One stored format can serve an owned type and its borrowed counterpart at once.
The implemented example is the string pair: the owned string and the borrowed
string slice both use UTF-8 bytes, both view as a borrowed slice, and both own as
the owned string. This lets a table treat the two as the same physical encoding
while callers use whichever type is natural. The shared type name for such a pair
is intentional, and it is the reason the two are table-compatible rather than
merely coincidentally similar.

## The value families

Two families of logical value share the one contract.

The **native** family covers types that are their own byte format: the numeric
scalars, the boolean, the character, the unit type, strings, byte buffers, and
fixed byte arrays, together with single-field newtypes that delegate to the byte
format of the type they wrap. Native values need no separate serializer; their
stored bytes are their in-memory bytes in a defined layout, and a native newtype
adds only a thin delegation to its inner representation. The native palette is
scoped to roughly the engine's own scalar-and-buffer palette, so "what can be
stored natively" is close to "what the engine stores directly."

The **encoded** family covers types that must be serialized, through a codec
selected by a storage tag that appears only in a table's type. Callers still
insert and read the bare payload; the tag chooses the serializer without changing
the caller-facing type. The primary encoded format is the archived zero-copy
encoding; a feature-gated JSON encoding is also available. The archived encoding
views as a borrowed archived root and is admitted only for types that pass a
compile-time placement proof, which `rkyv.md` describes in full. The JSON encoding
is not zero-copy: its view is an owned value, so a JSON column allocates on every
read, and its ordering behavior is discussed in `key.md`.

## Error model

Serialization and deserialization use a single error type that records which
phase failed — producing bytes, building a view, or converting to owned — together
with a message. It does not carry a payload type name. The engine boundary itself
stays infallible, because the engine's byte conversions cannot return a result, so
all fallible work happens above the engine. The panicking convenience forms report
the caller's location so a decode failure treated as a bug points at the code that
caused it.

## Compatibility with the engine's native values

The engine's native value implementations make different choices from this layer.
The engine reads an owned string where it reads a borrowed slice for the borrowed
string type, for example. RedbDber avoids that distinction by using its own byte
wrapper and making the owned and borrowed string types share one UTF-8 format.

The consequence is that RedbDber tables should be opened through RedbDber's own
storage API, not directly as native engine tables. RedbDber's type names are
project-defined and distinct from the engine's internal names, and the opaque
boundary name is what keeps the two from being confused.

## Engine API incompatibilities

The byte wrapper is compatible with the storage engine at the byte boundary, but
it is not a drop-in for every engine API, because the engine sees its value type
as raw bytes.

The ordinary write and read paths must be wrapped. The engine's insert paths
expect a borrowed value of the engine's value type, which here is raw bytes, and
do not invoke the logical encoding, so they cannot accept a logical value
directly. The engine's lookup, range, iteration, and removal paths return access
guards whose values are raw bytes, and do not invoke the logical view or owned
conversion.

Predicate-style APIs must not be exposed as logical predicates without an adapter,
because the engine hands the raw bytes to the predicate and a logical decoding
error would have nowhere to go unless the layer handled it before calling the
user's predicate. Reserve-style inserts are unavailable, because the wrapper does
not implement the engine's in-place value contract; a byte-level implementation
could be added later but would still expose raw mutable bytes and inherit the
exact-length and placeholder-insert constraints described above. Read-only and
untyped table handles are raw engine access paths useful for diagnostics,
migration, or recovery, but they bypass logical validation and are not part of the
normal logical-value API.

Finally, the byte wrapper is not usable as an engine key by itself, and it must
not be composed through the engine's native composite value and key
implementations for vectors, arrays, and tuples. Those composites would call an
element's byte conversions, and sometimes its comparator, on raw bytes rather than
on a logical value, so the composed type would perform no logical decoding,
validation, or ordering. The wrapper becomes an engine key only when a table
attaches an order to it, because ordering is a table-level decision rather than
something the value carries; the ordering contract is the subject of `key.md`,
and how a table attaches and records an order the subject of `table.md`.

## Scope and non-goals

This layer intentionally does not cover: key support and key ordering, which is a
table-level decision described in `key.md` and `table.md`; the compile-time
placement proof for the archived encoding, which lives in `rkyv.md`;
optional-value logical support; true write-side zero-copy; in-place mutation of
existing values, whether native or archived; reserve-style inserts; compatibility
with the engine's internal type names; and value size and paging policy. The
engine has large hard limits on value size; any smaller threshold for paged or
streamable records belongs to a separate layer, not to the value contract.

## Status and future work

The archived encoding depends on a serializer whose version, feature set, and
configuration are part of the persistent byte-format contract. The relevant
configuration and the rules for changing it are documented in `rkyv.md`; from the
value layer's side, it is enough to know that the archived path is opt-in and
gated, not automatic for every serializable type.

Two extensions are anticipated but not designed here. A reserve-based write path
becomes worth revisiting only if the engine exposes true raw page reservation or a
specific large-value peak-memory problem justifies the added complexity. A
byte-level in-place value implementation could be added for callers who need it,
with the caveats above.

## Outstanding questions

### Design decisions to make

- **Optional-value support.** Whether the layer should offer a first-class
  optional logical value, and if so whether it is a native construct or an encoded
  one, is undecided. Today an absent value is expressed by the table operation's
  not-found outcome rather than by an optional value type.

- **Insert compatibility beyond bytes and names.** Insert compatibility is not
  simply identical bytes or identical type names. Semantic wrappers and newtypes
  may share a physical encoding while still needing explicit compatibility rules
  at the storage-API layer. The exact rule set — when a shared physical encoding
  does and does not imply interchangeability — needs to be pinned down.

### Research questions to resolve

- **The stability of the byte-only boundary across engine versions.** The wrapper
  relies on the operational contract that the engine's insert-and-access
  representation is raw bytes and that reading back written bytes yields the same
  bytes. Confirm this holds across the engine versions RedbDber intends to accept,
  and characterize the fallback if a future engine release depends on a stricter
  value shape.

- **Engine value-size, key-size, and transaction-size limits.** Measure or
  document the engine's current limits so the boundary between storing a value as
  one record and paging it into a separate layer can be set on evidence rather
  than assumption.