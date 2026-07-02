# RedbDber Table Design

## Summary

A table is the persistent compatibility boundary. It binds a key specification, a
value specification, and a key order under a persistent name and a schema version,
and it is the unit against which stored data is declared compatible or rejected.
Keys and values are reusable parts that carry storage identities of their own; the
table is where those parts are assembled into a schema, where that schema is
persisted, and where any mismatch between the running build and the stored data is
detected.

This document covers what a table names, how tables and their parts are
identified, the descriptor that persists a table's schema, validation, the
migration contract, and table kinds. The value contract is the subject of
`value.md`; the contract an order must satisfy is the subject of `key.md`; the
archived path's admission rules are the subject of `rkyv.md`; the attribute that
declares a type's storage capabilities is the subject of `macros.md`.

## What a table names

A table names three things: the specification for its key, the specification for
its stored value, and the order imposed on its key bytes. The first two say what
the bytes are; the third says how the key bytes sort. The division of labor is
deliberate: anything reusable — the payload and its encodings — lives on the
specification, and anything particular to one use — the order, the version, the
persistent name — lives on the table. A type declares what encodings it supports;
a table declares which one it uses and, for its key, how those bytes are ordered.

This is what lets one part serve many uses. The same key payload, even under the
same encoding, may be ordered by identifier in one table and by scheduled time
then identifier in another, and the same value payload may be stored archived in
one table and as JSON in another, because those choices are the table's, not the
type's.

## Table identity: a persistent name and a schema version

A table is identified by a persistent logical name, global within one database.
The name is persistent identity, not a Rust implementation detail: renaming Rust
code does not move a table, and two tables cannot share a name.

Each table also carries a schema version. The version starts at zero and only
moves forward, and it stands for the whole of the table's schema: the key storage
identity, the key-order identity, the value storage identity, and the table's
meaning. It is bumped when any of those changes incompatibly — a serialized shape,
a field's meaning, the order — and not when Rust code is refactored without
persistent effect.

The version lives on the table rather than on keys and values because the table is
the only place all schema-relevant choices meet: a key specification does not know
which order a table imposes on it, and a value specification does not know what
its bytes mean to a particular table. Versioning the parts would also force every
consumer table to move in lockstep when a shared part changes; versioning the
table lets each consumer adopt a part's new identity on its own schedule.

Nor is the version made futile by the expectation that a migration rewrites data
into a fresh physical table. The version's job is detection, not migration.
Without a stored, validated version, an incompatible build opening old data either
fails row by row at decode time, which is late and confusing; reads wrong data
silently, when the change is byte-compatible but meaning-incompatible; or — if a
schema change implies a fresh physical name — finds nothing under the new name and
silently starts empty while the old data sits orphaned. The stored version turns
each of these into one loud failure at validation time. Decode errors cannot
substitute for it, because not every incompatible change changes bytes. Whether
the version is spelled only in the descriptor or is also woven into the physical
table name is an open decision recorded below; under either spelling the
descriptor records it and validation checks it.

## Key and value storage identity

Keys and values expose storage identity, not versions. A part's storage identity
is its logical payload name together with the identity of the encoding used and a
fingerprint of its serialized shape — one identity per payload-and-encoding pair,
so the same payload archived and as JSON is two distinct storable identities. This
is what keeps parts reusable: nothing table-specific rides on a key or value, so
one part can appear in many tables, under different encodings in different tables.

The fingerprint exists so that a change to a part's serialized shape is visible to
every table that binds the part. Each table's descriptor records the exact
identities it was created with; when a part drifts, every consumer table's
validation fails, each pointing at the changed identity, rather than one table
failing while the rest silently read a shape they were not created for.

Key ordering is deliberately not part of a key's storage identity. The same key
identity may be ordered differently by different tables, so order identity is
recorded per table, as the next section describes.

## Key order is table schema

The order a table imposes is part of that table's persistent schema, carried as a
persistent order identity in the table's descriptor. This is not bookkeeping for
its own sake. The order determines how the engine's tree is laid out and searched:
change the order, and the same stored records sort into different positions, so
lookups that worked before would miss. An incompatible change to a table's key
order is therefore a schema change on the same footing as an incompatible change
to an encoding — a version bump and a migration, never a silent swap.

The engine sees only opaque key bytes and cannot notice that the order behind them
changed, so the descriptor is the only place this invariant can live. A table that
accepts an encoding's default order records that default's identity like any
other, so even a change hidden inside a default is caught by validation rather
than quietly re-sorting a tree. What an order must guarantee — totality,
determinism, equality only for genuinely identical keys — is the subject of
`key.md`.

## The descriptor and the catalog

The database keeps an internal catalog, and the catalog is the logical authority
for which tables exist and what schema each has. Every application table has a
descriptor recording its persistent name, its table kind, its schema version, its
key storage identity, its key-order identity, and its value storage identity.

A physical table and its descriptor are created together, atomically, by the first
write transaction that touches the table; a read transaction never creates either,
and reading an uncreated table is the ordinary not-found outcome. Thereafter the
two correspond one-to-one: a descriptor without its physical table, or a physical
table without a descriptor, is an invariant or corruption failure, never
not-found. Because the engine reports one opaque type name for every logical value
and key, nothing at the engine boundary can tell schemas apart; the catalog is
where all of it is enforced.

## Validation

Validation compares the descriptor implied by the running code against the stored
descriptor, field for field: name, kind, version, key identity, order identity,
value identity. It never scans rows and never deserializes table contents. That is
what keeps it cheap enough to run unconditionally, and it is also the point:
validation checks declared compatibility, and the declarations are the contract.
Any divergence fails immediately and loudly, naming the table and the field that
changed. A mismatch is rejected, never guessed around or silently upgraded.

The invariant is that a table is never read or written before its descriptor has
been validated against the running build. Whether that happens lazily, when a
table is first touched, or eagerly for a registered set of tables when the
database opens, is an open decision recorded below; the invariant holds under
either model.

## The migration contract

The library detects incompatibility; the application migrates. The user's side of
the contract is small: bump the table version when the persistent table schema
changes, keep storage-identity fingerprints honest, keep each table's order stable
and total, and perform migrations by hand. When validation fails, the application
decides how old rows become new rows — typically by reading the old shape and
writing the new — and only then proceeds under the new descriptor. The library
never invents that mapping, because only the application knows what its old data
means.

Managed, in-library migration is deferred. When it arrives, it hooks at exactly
this detection point, and the detection contract above does not change.

## Table kinds

The descriptor records a table kind, and the base kind is the unique-key map.
Under any kind, the order's equality relation is key identity: two keys that
compare equal are one key to the engine (`key.md`). A kind that deliberately
equates distinct logical keys — a multimap, an index — must therefore be an
explicit, distinct kind recorded in the descriptor, never the accident of an order
that ignores a discriminating field. Public multimap support is deferred, and
whether non-unique kinds are offered at all is an open decision below.

## Status and future work

The table contract is settling toward a compile-time definition that names the key
specification, the order, the value specification, and the persistent schema:

```rust
trait Table {
    type Key: LogicalValue;
    type KeyOrder: KeyOrder<Self::Key>;
    type Value: LogicalValue;

    const NAME: LogicalTypeName;
    const VERSION: usize;
    const KEY_ORDER: LogicalTypeName;
}
```

The key and value storage identities are expected to be derived from the
specification types rather than restated per table, so a table cannot misstate the
identity of a part it binds. An earlier sketch of a per-key versioning facility is
superseded by table-owned versioning and awaits removal.

## Outstanding questions

### Design decisions to make

- **Is cataloging all tables nessecary to provide validation.** Maintaining an index of tables is another complexity. If it can be avoided it would be good. But can we do so while still catching issues regarding changes of tables at startup time?

- **Where the version is spelled.** Either the physical table name is stable and
  the version lives only in the descriptor, or the physical name itself encodes
  the version. Both fail loudly, because the catalog is authoritative either way.
  The real difference is migration mechanics: a version-encoded name lets old and
  new physical tables coexist, which permits incremental copy-migration across
  many transactions and a crash-safe cutover; a stable name means migration must
  rewrite in place or stage through a temporary, within whatever transaction-size
  limits hold.

- **How storage-identity fingerprints are produced.** Declared by hand, which is
  simple and stable but only as honest as its author, or derived from the type's
  persistent-relevant structure, which catches accidental drift but must ignore
  pure Rust refactors and stay stable across toolchains. What a fingerprint must
  be sensitive to — serialized layout certainly; renames that do not change bytes,
  undecided — is part of the same decision.

- **Eager registration versus lazy first-access validation.** The accepted
  baseline validates a table when it is first accessed. Eager validation of every
  table at open would catch drift at startup even for rarely-touched tables, but
  needs a registration mechanism, since the language offers no global registry of
  table definitions — an explicit list handed to open, or a collected one.

- **Non-unique table kinds.** Whether multimap or index kinds are offered, how the
  descriptor distinguishes them, and whether the unique kind can do anything to
  reject an order that equates distinct logical keys, given that an order's
  equality relation cannot in general be proven from outside.

- **Whether the encoding default order remains permanent sugar.** Keeping a
  codec's comparator as a reusable default is convenient, but whether it stays a
  first-class part of the design or is eventually folded away in favor of
  always-explicit table orders is undecided.

- **Where a table with an unorderable key fails.** A table that keys on a value
  with no total order available or supplied must fail when the table is defined,
  not when data is touched; making that failure's location predictable and its
  message clear is a design obligation not yet pinned down.

### Research questions to resolve

- **Migration cutover atomicity and size.** Confirm that one write transaction can
  create a new physical table, copy rows, update the descriptor, and remove the
  old table atomically at realistic sizes, and establish where transaction-size
  limits force incremental migration instead — an input to the version-spelling
  decision above.

- **Fingerprint determinism.** If fingerprints are derived, establish that they
  can be computed deterministically from persistent-relevant structure alone, and
  that they remain stable across compiler and serializer releases that do not
  change stored bytes.