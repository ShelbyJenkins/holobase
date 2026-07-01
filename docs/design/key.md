# RedbDber Logical Key Design

## Summary

Key ordering is a table-level decision. A key type defines only its data model and
the storage formats it supports — how its bytes are produced and viewed — and each
table that uses it chooses how those key bytes are ordered. This fits the existing
table model, in which keys and values are reusable across tables and may use
different encodings in different tables: comparator choice belongs in that same
table-local bucket. The payoff is flexibility. One key payload can back several
indexes or access patterns without being forced onto a single global comparator —
one table can order jobs by identifier while another orders the very same key
payload by scheduled time and then identifier.

This document explains the split between a key's data, its byte encoding, and a
table's ordering; why ordering is table-local and part of the table's persistent
schema; why the chosen comparator must be a compile-time type with an infallible,
total order; how encodings still supply default orders so tables that do not care
get sensible behavior; and the identity hazard that comes with custom ordering.
Value semantics themselves — encoding, decoding, views, the byte boundary — are the
subject of `value.md`. The archived encoding's ordering boundary is the subject of
`rkyv.md`. This document covers only what it means to order a key.

## Three concepts, kept apart

Three things that were previously entangled are separated here: the payload, which
is the Rust data model; the value specification, which is how bytes are produced and
viewed; and the table key order, which is how a particular table orders those key
bytes. Ordering was formerly attached to the value specification, and through it to
the encoding, which made a comparator effectively global for a payload-and-encoding
pair. That placed ordering too low in the stack. An order is not a property of a
key's data, and it is not a property of the bytes an encoding produces; it is how a
specific table reads an order into those bytes. Pulling ordering out to the table is
what lets the same encoded key mean one order in one table and a different order in
another.

## Ordering is a table-level decision

A table names three things: the value specification for its key, the value
specification for its stored value, and the order to impose on its key bytes. The
first two say what the bytes are; the third says how to sort them. Because the same
key payload, and even the same encoding, can appear in more than one table, the
order is exactly the kind of thing that must be chosen per table rather than fixed
on the type.

This lines up with the rest of the table model. Keys and values were already
intended to be reused across tables and to use different encodings in different
tables, so key and value identity is already table-local. Comparator identity
belongs in the same place. The concrete benefit is that a single key payload can
participate in multiple tables with genuinely different orders — the natural way to
express multiple indexes over the same data — without any global comparator standing
in the way.

## Comparator identity is part of the table's persistent schema

The order a table imposes is part of that table's persistent schema, carried by a
stable order identity and checkable against the catalog. This is not a cosmetic
classification. The order determines how the storage engine's B-tree is laid out and
interpreted: change the order, and the same stored records sort into different
positions, so lookups that worked before would miss. An incompatible change to a
table's key order is therefore a schema change on the same footing as an
incompatible change to a key's encoding — it requires a version bump or a new table,
not a silent swap. The storage engine sees only opaque key bytes and cannot detect
that the order behind them changed, so the table layer is the only place this
invariant can be enforced, and it enforces it by treating the order as named,
versioned schema.

## The comparison contract is infallible

Whatever order a table chooses must satisfy the storage engine's comparison
contract, and that contract is unforgiving. The engine compares keys constantly and
deep inside its data structures, and its comparison cannot report failure: it asks
which of two byte strings is smaller and expects an answer in every case. So a
table's order must be genuinely total over every byte string the engine might hold,
and comparison must always return an ordering.

Because the engine's key comparison is resolved at the type level rather than
through a runtime callback, a table's chosen order is represented by a compile-time
type, not a runtime closure. A table selects an order type, and that type supplies
the comparison. This keeps the byte-only storage boundary intact: the boundary piece
that presents a value to the engine is parameterized by the table's order, and it
becomes usable as an engine key only once an order is attached to it. Ordering thus
enters at the table layer without the value itself carrying a comparator and without
disturbing the fact that the engine sees nothing but bytes.

## Corruption during comparison is a panic, by design

Because comparison cannot fail, malformed stored bytes encountered during a
comparison cause a panic, and this is the right behavior for any order a table might
choose. Well-formed keys always compare cleanly, so the panic path is reached only
when the stored bytes are already corrupt — a situation that already violates the
engine's integrity assumptions. The alternatives are worse: inventing an order for
garbage would let corruption propagate silently into the tree and produce wrong
results on later lookups, whereas a panic surfaces the corruption loudly at the
moment it is first observed. This is the one place the ordering path diverges from
value reads, which are fallible and return a recoverable error, because a read has
somewhere to put an error and a caller who can act on it while a comparison has
neither.

## Encodings supply default orders; tables may override

An encoding provides a default order so that a table which does not need custom
ordering gets sensible behavior for free, and how much work that default does depends
on the relationship between the encoding's byte layout and the type's logical order:

- For strings and byte buffers, the stored form already sorts in logical order under
  plain bytewise comparison, so the default order compares the raw bytes directly,
  with no decoding. This is the cheapest and most robust case.

- For fixed-width numbers, the compact little-endian form does not sort numerically,
  so the default order decodes both operands and compares their numeric values. The
  encoding stays compact and fixed-width while paying a small, bounded decode per
  comparison, because the byte order and the numeric order genuinely disagree.

- For the archived and JSON forms of composite types, neither byte layout is
  guaranteed to sort in logical order. The archived default can, where the type
  permits, order directly on the archived representation while reading only the
  fields that matter; the JSON default reconstructs both sides and compares the
  values.

A table that needs a different order supplies its own order type in place of the
default. The point of the change is precisely that the default is a convenience, not
a constraint: the encoding no longer owns the only comparator, and a table is free to
impose an order the encoding's default does not.

## Comparison avoids reconstructing the value where the order allows

Reconstructing both operands into full logical values is the least desirable way to
compare, so any order — default or custom — prefers to do less. A byte-lexicographic
order does no decoding; a numeric order decodes only the scalar; a custom archived
order can read only the fields that matter directly from the archived bytes. Full
reconstruction is a fallback for orders that have no order-preserving byte layout and
no partial-read structure to exploit. Whenever an order reads directly from the bytes
rather than reconstructing, that direct reading must agree exactly with the intended
logical order, or callers reasoning about which key is smaller would get one answer
while the tree used another.

## Not every value has a natural total order

Because an order must be total, some values have no default order a table can use.
Floating-point values are the clearest case: they have no total order, so no default
order is offered for them, and a table would have to supply a custom total order or
avoid them as keys — mirroring the storage engine's own refusal to make them keys.
More generally, a composite type whose byte layout sorts differently from its logical
order needs an order that reproduces the intended logical order, or it is used
value-only. Ordering eligibility is thus a real property checked at the table, not an
assumption: a table that wants to key on a value must have a total order for it,
whether the encoding's default or one the table supplies.

## The identity hazard: comparator equality is key identity

Moving ordering to the table is powerful, and it comes with a hazard that must be
stated plainly. Under a table's order, a comparison result of "equal" is not merely
"same sort bucket" — it is table key identity from the storage engine's perspective.
Two keys that compare equal are treated as the same key.

A custom order must therefore be total, deterministic, and return "equal" only for
what is genuinely the same logical table key. An order that ignores a discriminating
field — ordering scheduled jobs by their scheduled time alone, for instance — makes
two distinct jobs scheduled at the same time compare equal, and the engine will treat
them as one key. That is acceptable only for a deliberately non-unique abstraction
that the table layer explicitly supports, such as a multimap or an index; otherwise
the key must include a unique tiebreaker so that distinct logical keys never compare
equal. A key of scheduled time and then identifier is safe because the final field
breaks ties; scheduled time alone is not. Encoding must also stay deterministic, so
that the same logical key always produces the same bytes and lands in the same place;
identity is defined by the order's equality relation, and both the encoding's
determinism and the order's discipline about equality are load-bearing for it.

## Relationship to the storage engine's key contract

The byte wrapper that presents every value to the engine is deliberately not an
engine key on its own; it becomes one only when a table attaches an order to it. A
blanket rule that any bytes are a key ordered bytewise would be wrong, because most
encodings are not order-preserving as raw bytes and a comparison over structured
bytes cannot report failure from inside the engine. The order is what makes a value a
key, and the order comes from the table. This restriction is carried twice by
multimap tables, which require both the key and the stored value to be keys, so both
must have a table-supplied order; a value with no order cannot be a multimap value.
The engine-boundary reasons the wrapper cannot be a general key are described from
the value side in `value.md`; this document is the source of truth for how an order
is attached and what it must guarantee.

## Status and future work

The table contract carries the key's value specification, the stored value's
specification, the key order, a persistent table name, a schema version, and a
persistent key-order identity. Its shape is settling toward:

```rust
trait Table {
    type Key: LogicalValue;
    type KeyOrder: KeyOrder<Self::Key>;
    type Value: LogicalValue;

    const NAME: LogicalTypeName;
    const VERSION: usize;
    const KEY_ORDER: LogicalTypeName;
}

trait KeyOrder<K: LogicalValue + ?Sized>: 'static {
    fn compare(data1: &[u8], data2: &[u8]) -> core::cmp::Ordering;
}
```

Existing per-encoding comparison becomes the default-order sugar rather than the only
path: a default-order adapter reduces to a codec's own comparator, preserving the
current native, JSON, and default archived behavior for tables that opt into it. The
former payload-level archived key trait is replaced by a table-side archived-ordering
helper plus a reusable adapter that owns the validated, alignment-checked access to
the archived bytes; a table supplies only the archived-comparison policy, and the
default policy reconstructs both sides and compares. Schema versioning and migration
remain deferred; this change reinforces that a table owns its schema version and now
also its key-order identity, which leans the still-open question of where versioning
lives toward the table, though the earlier sketch of a per-key versioning facility
has not yet been reconciled with that lean.

## Outstanding questions

### Design decisions to make

- **Whether every key order must carry a persistent identity, and how it is
  checked.** A named, catalog-checkable order identity is intended, but whether it is
  mandatory for every table and how strictly the catalog validates it — including
  across builds — is not settled.

- **How the table layer enforces that a key specification has an order, and where the
  error surfaces.** A value used as a key must have an order; the layer must reject a
  table that supplies none, and the location and clarity of that error need to be
  pinned down so it is predictable rather than surprising.

- **Whether deliberately non-unique keys are a supported table kind.** The contract
  could forbid an order that returns "equal" for distinct logical keys outright, or it
  could permit it under an explicit non-unique table kind such as a multimap or index.
  Which of these the table layer offers, and how it distinguishes the two cases, is an
  open decision.

- **Whether the encoding's default order remains permanent sugar.** Keeping a codec's
  comparator as a reusable default is convenient, but whether it stays a first-class
  part of the design or is eventually folded away in favor of always-explicit table
  orders is undecided.

### Research questions to resolve

- **Comparator "equal" as key identity across every engine operation.** Confirm the
  storage engine treats a comparison result of "equal" as key identity in every
  operation RedbDber relies on, even when the encoded byte sequences differ, and that
  no maintenance, compaction, or verification path assumes byte equality instead. This
  becomes load-bearing once tables may supply custom orders whose equality relation is
  broader than byte equality.

- **Total-order guarantees for custom and fallback orders.** Prove and test that
  operand preparation, whatever fixed ordering is chosen between well-formed and
  malformed operands, and the ordering among malformed operands together satisfy
  antisymmetry, transitivity, and totality for every byte string; determine whether a
  non-panicking total-order fallback for malformed key bytes is preferable to the
  current panic; and establish whether a table-supplied order can be prevented from
  violating these properties without an early, repeatable diagnostic during
  development.