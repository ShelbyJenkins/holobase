# RedbDber Archived Zero-Copy Admission Design

## Summary

RedbDber admits some serialized values onto a direct zero-copy path, where a read
returns typed references that borrow straight from the bytes the storage engine
returns, with no copy and no per-type boilerplate at the engine boundary. This
document is about the one guarantee that makes that path safe to offer, and about
the design that delivers the guarantee on stable Rust without walking a type's
internals from the outside.

The guarantee is placement independence: a value accepted onto the direct path
must never read differently, or fail differently, merely because the engine placed
its bytes at one byte address rather than another. The design that delivers it is
self-registration: a type earns a place on the path by declaring itself a member
and checking itself, and the whole-graph guarantee is assembled from many small
local checks plus a membership requirement on the types a value reaches, rather
than from a central traversal that stable Rust cannot express.

The value contract this path plugs into is described in `value.md`; the ordering
contract for keys on this path is described in `key.md`, and the table schema that
records a chosen order in `table.md`. This document covers why the placement
guarantee is necessary, why it takes the form it does, and why the design is
distributed rather than central.

## The placement guarantee, and why it is stronger than memory safety

The storage engine returns the exact bytes that were stored, but it gives no
per-value contract about the address of the slice it returns. The same stored
bytes may be handed back at different byte offsets on different reads, in different
builds, or in production versus testing. A serialized form whose reads depend on
the alignment of that address would then be able to validate at one offset and
fail at another — same bytes, different placement, different outcome.

That is the failure this design rules out. It is not a memory-safety hole: reads
already go through the serializer's safe, validating access, which inspects the
actual byte slice at runtime and refuses an unsound read rather than performing
one. Safe access protects memory safety on its own. What safe access does not
prevent is *intermittent, placement-dependent* failure — a value that reads
cleanly in every test because the test offset happened to suit it, and then fails
in production because a different offset did not. A read that succeeds or fails
based on where the engine put the bytes is unacceptable on a direct storage path,
and closing that gap is the entire purpose of the admission design.

## Why alignment-1-everywhere is the resolution

The way to make placement irrelevant is to require that every serialized object
reachable from a stored value can be read from any byte address. A serialized
graph in which every node needs only byte alignment can be viewed at any offset,
so the engine's placement can never change whether a read succeeds.

The serializer's unaligned configuration is necessary for this but not sufficient
on its own. It makes the serializer's primitive representations readable from any
byte offset, but it does not by itself prove anything about a whole graph. A value
can have a root that reads from any offset while data it points to, stored
elsewhere in the buffer, still requires stronger alignment — a container's header
may be byte-aligned while the elements it references are not. A guarantee about the
root alone is therefore useful but incomplete. What is needed is a guarantee that
covers the root, every inline sub-object, and every out-of-line object the value
can reach.

## How the proof is distributed

The whole-graph guarantee rests on one structural fact and one requirement, and
falls out of their combination by induction.

The fact is that inline data folds upward. A Rust type is at least as aligned as
anything stored inline within it, and the serializer stores struct fields, enum
payloads, and array and tuple elements inline in the serialized parent. So a
single check that a type's serialized root needs only byte alignment already
establishes the same for every *inline* serialized sub-object of that type. No
descent into inline structure is required; the alignment-maximum rule performs
that descent for free.

The requirement is that out-of-line data is reached only through element types
that are themselves admitted. Container contents that live elsewhere in the buffer
— vector elements, boxed targets, string bytes, map and set contents — are reached
by a relative pointer, and the alignment of the header that holds that pointer says
nothing about the alignment of what it points to. So each such element type is
required, by an ordinary bound, to be a member of the path, and every member has
its own root checked: types that go through the attribute check themselves at their
own definition, and the foreign floor types are checked by a witness beside their
declaration.

Put together, over the finite graph of admitted types: if every member's
serialized root is checked to need only byte alignment, and admitting any container
requires admitting the element types it reaches out-of-line, then every serialized
object reachable from an admitted root needs only byte alignment. The base case is
each leaf's self-check; the inductive step is that a type is safe when its own root
is safe, which covers its inline data, and its out-of-line element types are
admitted, which means they too were self-checked. The container declarations supply
the single-step edge from a container to its element type; the types a user writes
are terminals that already checked themselves.

## Why the proof is distributed and not central

The natural question is why this is assembled from local checks and membership
edges instead of one recursive check that walks a type's serialized graph and
verifies alignment everywhere. The answer is that stable Rust cannot express that
walk, and the distributed design is the best the language allows.

A single alignment check is inherently inline-only. It reports the alignment of a
type's own serialized form, which for a container is the alignment of its header —
a relative pointer and a length, byte-aligned under the unaligned configuration —
not the alignment of the elements the header points at, which live elsewhere. To
check those, one must go from the container type to its element type and recurse,
and two facts make doing that generically impossible.

There is no reflection. Nothing in the language or the serializer yields "the set
of out-of-line payload types a container points at" as a type-level list one can
iterate. A vector projects to its element type, a map to its key and value types, a
box to its target type — these are different projections, one per container, known
only to that container's author. There is no general trait that surfaces a type's
out-of-line payloads. So the "extract the element and recurse" step must be written
once per container, and writing it *is* the container's membership declaration: its
bound on the element type is the recursion edge.

And the recursion must terminate. Once a container's declaration recurses into its
element via a membership bound, the chain has to bottom out, which means leaf types
must carry the membership marker themselves. One cannot cover every leaf with a
single blanket declaration while special-casing containers, because that is
specialization, which is not available on stable and would be unsound for this kind
of alignment reasoning anyway; nor can a blanket declaration be conditioned on an
alignment predicate, because bounds are trait bounds, not compile-time booleans.
The alignment fact can only be asserted inside or beside a declaration that already
exists for a type, so a fixed set of base-case declarations is unavoidable.

A macro does not escape any of this. Expanding a type that has a field of some
container of some foreign element, the macro holds the tokens for the field type
but not the definition of the element type, which may live in another crate. It
cannot open that type and recurse; its only move is to emit a deferred requirement
and let something resolve it later. The mechanism that resolves deferred per-type
facts transitively, across independent expansions and across crates, is the trait
system. Rebuilding that as a hand-rolled naming convention would be strictly worse:
no coherence, no orphan rules, silent success on a typo, and breakage across crates.
A macro could instead carry the base cases as token-matched arms, but that trades
"handle each primitive once by identity" for "anticipate every spelling of each
primitive," and token matching sees spellings while trait resolution sees identity.

Self-registration is the design that this structure permits. It makes the recursion
unnecessary for the types a user owns — each self-checks and self-registers, so a
parent only requires membership and never inspects a child — which removes the
entire user-facing list. What remains is a fixed floor of foreign base-case types.
That floor is load-bearing and irreducible, but it does not grow with the domain
model. The only way to avoid it entirely is to not need the compile-time guarantee
at all, which is the alternative discussed at the end of this document.

## Division of responsibility

The runtime library owns the membership marker, the alignment self-check, the
audited floor of foreign types, a reusable ordering boundary and a default ordering
policy for archived keys, and the codec that gates on membership and forces the
self-check at the read and compare boundaries.
The attribute owns only the one thing ordinary code cannot do: reading a struct or
enum and listing its field and variant payload types, so those types can be
required to be members. The attribute never walks nested types, never inspects a
container's internals, never writes an alignment check, and never emits a key
comparator — how an archived key is ordered is a table decision rather than a
property of the type (see `table.md`). The alignment-maximum rule, the container
declarations, and the membership graph do the placement work; the attribute only
supplies the local shape. The attribute's own design is the subject
of `macros.md`.

## The floor of foreign types

The only hand-written admissions are for types a project does not own and cannot
annotate: the primitive scalars, the owned string, a small set of containers, and
the empty phantom marker. This set is fixed and small, and — importantly — it does
not grow as the domain model grows. Every struct and enum a user writes registers
itself through the attribute, so the floor is only ever the foreign base cases.
Its scope is deliberately tied to the storage engine's own value palette, so that
"what may be nested inside a stored type" is the same question as "what the engine
stores directly." Widening it beyond that palette is a local change in the runtime
library — one admission plus, for an out-of-line container, one witness — and the
attribute never changes.

Each floor admission is an audit claim, and a witness beside it turns the claim
into a machine-checked one. The witness matters because a foreign type can be
reached *only* out-of-line: a primitive can appear solely as the element of a
container and never inlined in any struct, and in that case its alignment would
otherwise never be forced. The witness forces it regardless.

Whether a witness is meaningful, and how many, depends on how a container's
serialized contents are laid out. For out-of-line containers, whose header is a
relative pointer and length whose alignment does not depend on the element type,
one concrete witness validates the header for all element types, so a single
witness suffices. For an inline-tagged container, whose payload rides on the
element's own membership but whose serialized form adds a tag, a concrete witness
validates the tag's shape. For inline payload-only containers such as fixed arrays
and tuples, no witness is added at all: the container's serialized alignment is the
maximum of its payload alignments, which bubbles into any containing root and rides
on each payload's own self-check, and a concrete witness would prove only a single
instantiation and give false confidence. The number of tuple sizes admitted mirrors
the engine's own support for tuple values; it bounds only how large a tuple payload
may be, not how many fields a struct may have, because a struct's fields are
required through a where-clause rather than a fixed-size tuple, and where-clauses
are unbounded.

Types with sharing or interior mutability — reference-counted pointers, weak
pointers, raw pointers, references, synchronization primitives — are never admitted
to the floor without a specific, reasoned audit. They are exactly the shapes whose
placement and aliasing behavior the simple alignment argument does not cover.

## Rejections and the assumption the proof depends on

The proof assumes that a source field type corresponds to its ordinary serialized
graph. Several inputs break that assumption and are rejected by default, not
because they always fail elsewhere — some compile while proving the wrong thing —
but because they invalidate the reasoning that admission relies on.

The clearest case is a field-level serializer override that redirects how a field
is serialized. The membership requirement emitted for that field describes the
field type's *ordinary* serialized form, while the actual serialized field is
whatever the override produces. The root self-check offers only partial protection
here: an override whose output is stored inline in the parent and needs stronger
alignment does raise the parent's root alignment and is caught, but an override
whose header is byte-aligned while its out-of-line data needs stronger alignment is
not caught, because the header rides on a membership requirement that describes the
wrong thing. Because that residual gap exists, such overrides are rejected outright,
to be supported later only through an explicit, audited override proof. Custom
serialized representations, serialization controlled outside the attribute, and
non-owned borrowed designs are rejected for the same reason: each severs the link
between the source type and the serialized graph the proof reasons about.

Visible alignment overrides are rejected as well. An alignment override on the
source type cannot be relied upon to reach the serialized layout the proof checks,
so permitting it would let the self-check describe a layout other than the one being
stored. Forbidding it keeps the self-check anchored to the actual serialized form.

## Concrete-shape and recursion policy

A stored type on this path must be a single concrete shape. Payload-owned type
parameters and const parameters are rejected, because the serialized layout —
including its alignment — is part of the on-disk format, and a parameter would make
that layout depend on the instantiation. The eager root check emitted at a type's
definition must check the actual layout being admitted, and that is only possible
when the layout is fixed. This restriction applies to a payload's own parameters
only. It does not reject a concrete type that contains a generic container, because
that container's instantiation inside a concrete type is itself concrete, and its
membership reduces through the floor to the admission and witnesses for its element
and header.

Recursive types fail closed, and the mechanism is worth understanding because it is
a consequence of the design rather than a special case bolted on. A recursive type's
root self-check *passes*: its serialized root inlines a container header, which needs
only byte alignment. The failure is in membership. The type's admission requires the
admission of the container it holds, which requires the admission of the type itself,
and because the membership marker is an ordinary, non-coinductive trait, that is a
resolution cycle. The declaration compiles in isolation, because its requirement is
only checked when the declaration is used to satisfy a bound, and the cycle surfaces
the moment the type is actually stored — used through the codec or nested in another
admitted type — as a compile-time error. That is the fail-closed behavior wanted.
A friendlier, targeted diagnostic could be produced by detecting direct
self-reference during expansion, and supporting genuinely recursive serialized
graphs later would require a different strategy — an audited recursive marker, a
cycle-aware derivation, or the runtime aligned-copy path discussed below — because
each sidesteps the membership graph that makes the simple case fail closed.

## Ordering archived keys

Ordering an archived key is a table decision, not a property of the type; the
ordering contract lives in `key.md` and the table's selection and recording of an
order in `table.md`. What the archived path contributes is the mechanism a
table's order is built on: a reusable ordering boundary that owns the validated,
alignment-checked access to the archived bytes and turns malformed key bytes into a
panic, because the engine's comparison is infallible and has no channel for an error.
Over that boundary a table selects an archived-comparison policy. The default policy
reconstructs both sides and compares them; a table may instead compare directly on
the archived representation, reading only the fields that matter, in which case that
direct ordering must agree exactly with the type's intended logical order. Not every
archived value has a sensible order — a type without a total order, or one whose
archived layout would sort differently from its logical order — and such a value is
used value-only unless a table supplies a custom total order for it. The archived
path thus provides the boundary and a default; the table provides the policy.

## Runtime validation remains mandatory

The admission gate proves placement independence, not byte validity. It removes the
engine's placement as a source of read failure; it does not vouch for the bytes
themselves. Every read still goes through the serializer's safe, validating access,
which is what catches corruption, truncation, invalid relative pointers, invalid
enum tags, invalid string data, and schema drift visible to byte checking, as well
as correct-looking bytes read under the wrong table. The gate and runtime validation
are complementary: the gate makes a read's success independent of placement, and
runtime validation makes it dependent on the bytes actually being valid.

## Persistent format policy

The serialized format contract pins the serializer's version, its feature set, its
endianness, its pointer-width setting, and its unaligned setting, together with the
serialized layout of every stored type and the logical type and table names. Key
ordering is deliberately not part of this contract: how a key's bytes are ordered is
table schema (see `table.md`), so changing an order is a table-schema change rather
than a serialized-layout change. Changing an encoding-relevant setting, or changing a serialized layout
incompatibly, requires either a migration or a new logical type or table name,
because the engine sees stored values as opaque bytes and will not distinguish
serialized schema versions on a project's behalf.

The floor witnesses double as the tripwire for the pinned configuration. If a future
serializer upgrade changed the alignment of some serialized representation, the
corresponding witness would fail to compile, which forces a deliberate re-audit
rather than allowing a silent change to the on-disk format. The witnesses are thus
not only part of the proof; they are the guard that a format-relevant change cannot
slip through unnoticed.

## Status and future work

The floor is scoped to the storage engine's value palette. Widening it — boxed
values, result types, ordered maps and sets — is anticipated and follows the same
recipe: an admission with a membership bound on each type parameter, plus a header
witness for out-of-line containers. For example:

```rust
unsafe impl<K: RkyvAdmitted, V: RkyvAdmitted> RkyvAdmitted
    for std::collections::BTreeMap<K, V> {}
const _: () = assert_root_align_1::<std::collections::BTreeMap<u8, u8>>();
```

Each such widening requires auditing the archived layout of the new type and adding
a witness for any out-of-line container before it is admitted.

Recursive and generic serialized graphs are out of scope for the current
compile-time design and would require one of the alternative strategies noted above.

## Considered alternative: runtime aligned-copy

If the fixed floor were judged too high a cost, there is a second stable-Rust design
that needs no membership marker, no floor, and no emitted bounds, at the price of the
compile-time guarantee and of unconditional zero-copy. Instead of *proving*
out-of-line alignment, one can *guarantee* it by placement: copy the engine's bytes
into an aligned buffer before access. This supports any serializable type, because
the base alignment is under the reader's control rather than the engine's.

Zero-copy can be retained for the common case with a hybrid read: attempt a direct
borrow of the engine's bytes, and if validation rejects it — whether for
misalignment or for corruption — copy into an aligned buffer and try once more. Valid
data always ends in success, directly when the engine's offset suited the archive and
via the copy otherwise; corrupt data fails both attempts and returns an error. The
outcome is placement-independent, and only cost varies. Under the unaligned
configuration the overwhelmingly common serialized graph needs only byte alignment
everywhere, so the direct borrow essentially always succeeds and the copy branch
almost never fires.

Two honest caveats keep this from being free. The borrowed view type must change if a
copy can happen, because a borrow of the engine's bytes and a borrow of a local
aligned buffer have different lifetimes, so the copy path must return an owned or
copy-on-write handle rather than a bare borrowed reference. And keys hit validating
access on the hot comparison path, so a key needing stronger-than-byte alignment
would copy on every comparison — though simple keys almost always need only byte
alignment and never copy.

This trades "misalignment is a compile error" for "misalignment is a transparent
copy," and in exchange deletes the membership marker, the floor, and every emitted
bound. The chosen design is preferable when the compile-time placement guarantee is
worth a fixed, small floor; the aligned-copy design is preferable when zero
hand-written declarations matter more than that guarantee. Recording the trade here
is deliberate: the floor is a real cost, and the choice to pay it rather than adopt
the copy is a design decision, not an oversight.

## Outstanding questions

### Design decisions to make

- **Whether to offer the aligned-copy path as an opt-in.** The compile-time gate and
  the runtime aligned-copy approach are not mutually exclusive. It is undecided
  whether over-aligned types should be storable at all via an opt-in aligned-copy
  path, so that a type the gate rejects has a supported home rather than none, at the
  cost of a second read model and a different view lifetime.

- **A friendlier recursion diagnostic.** Recursive types currently fail as a
  membership cycle at the point of storage. Whether the attribute should detect direct
  self-reference and emit a targeted error instead of leaving the cycle to surface on
  its own is an open call, weighed against keeping the attribute thin.

### Research questions to resolve

- **Serializer compatibility corpus.** Define golden serialized values and keys that
  gate serializer upgrades and format changes, and confirm which serializer patch and
  minor releases are byte-compatible under the pinned format-control settings. The
  floor witnesses catch alignment changes; a corpus is needed to catch
  representation changes that preserve alignment but alter bytes.

- **Confirming the pinned configuration holds across upgrades.** Verify, for each
  serializer version RedbDber intends to accept, that the unaligned, fixed-endianness,
  fixed-pointer-width configuration actually yields byte-aligned serialized roots for
  every floor type, so that the witnesses continue to reflect the real on-disk layout
  rather than passing by coincidence.