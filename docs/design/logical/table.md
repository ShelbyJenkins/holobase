# RedbDber Table Design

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

## Table identity: a versioned persistent name

A table is identified by a persistent logical name, global within one database,
and a schema version that starts at zero and only moves forward. The version
stands for the whole of the table's schema — the key storage identity, the
key-order identity, the value storage identity, and the table's meaning — and is
bumped when any of those changes incompatibly, never for Rust refactors without
persistent effect.

The two are spelled together as the table's physical name: one logical table, at
one version, is one physical table. A version bump therefore names a fresh
physical table, and the old data remains under the old versioned name until a
migration retires it. This is deliberate. It lets an old and a new version
coexist while a migration runs, and it puts the version where the engine's own
name lookup sees it rather than in bookkeeping beside it. Outside a migration,
exactly one version of a logical table exists.

The version lives on the table rather than on keys and values because the table
is the only place all schema-relevant choices meet: a key specification does not
know which order a table imposes on it, and a value specification does not know
what its bytes mean to a particular table. Versioning the parts would also force
every consumer table to move in lockstep when a shared part changes; versioning
the table lets each consumer adopt a part's new identity on its own schedule.

Nor is the version made futile by the expectation that a migration rewrites data
into a fresh physical table. The version's job is detection, not migration.
Without a validated version, an incompatible build opening old data either fails
row by row at decode time, which is late and confusing; reads wrong data
silently, when the change is byte-compatible but meaning-incompatible; or —
because a bump names a fresh physical table — finds nothing under the new name
and silently starts empty while the old data sits orphaned. The versioned name
turns the first two into a loud failure at open, and the third into a loud
failure under the absence rule described with validation below: an absent table
counts as new only when no other version of it exists. Decode errors cannot
substitute for any of this, because not every incompatible change changes bytes.

## Table kinds

The engine itself stores and enforces the base distinction: a table is a
unique-key map or a multimap, and opening one as the other fails like any other
mismatch, so kind needs no spelling in the grammar. The unique-key map is the
base kind. Under any kind, the order's equality relation is key identity: two
keys that compare equal are one key to the engine (`key.md`). A kind that
deliberately equates distinct logical keys — a multimap, an index — must
therefore be an explicit, distinct kind, never the accident of an order that
ignores a discriminating field. Public multimap support is deferred, and whether
non-unique kinds are offered at all is an open decision below.


## Key order is table schema

The order a table imposes is part of that table's persistent schema, carried as a
persistent order identity in the identifiers the table declares. This is not
bookkeeping for its own sake. The order determines how the engine's tree is laid
out and searched: change the order, and the same stored records sort into
different positions, so lookups that worked before would miss. An incompatible
change to a table's key order is therefore a schema change on the same footing as
an incompatible change to an encoding — a version bump and a migration, never a
silent swap.

The engine sees only opaque key bytes and cannot notice that the order behind
them changed — but it does compare declared type names, so the order identity is
spelled into the key's declared name beside the key's storage identity, and an
order change fails an open exactly as any other schema change does. A table that
accepts an encoding's default order records that default's own identity in the
name like any other, so even a change hidden inside a default is caught rather
than quietly re-sorting a tree. What an order must guarantee — totality,
determinism, equality only for genuinely identical keys — is the subject of
`key.md`.

## The schema lives in the engine's identifiers

The storage engine persists, for every table, exactly the identifiers a schema
needs: the table's name, its kind, and the declared type names of its key and its
value — and it compares the declared identifiers against the stored ones on every
open, failing loudly on any mismatch. RedbDber places its whole schema into those
slots. The logical name and version are the table name; the value's storage
identity is the value type name; the key's storage identity and the table's order
identity are the key type name; the kind rides on the engine's own map/multimap
distinction.

Nothing is stored beside the data. There is no descriptor to create atomically
with a table, no catalog to keep one-to-one with physical tables, and no second
validator maintained beside the engine's. A table exists exactly when its
physical table exists: the first write transaction that touches a table creates
it under the declared identifiers, and a read never creates anything.

The cost is stated plainly. The identifiers form a small grammar, and that
grammar is itself persistent format: its spelling must stay as stable as any
serialized layout, and adding a schema component later means extending the
grammar compatibly. And because the engine's check is string equality, a
dishonest fingerprint lies here exactly as well as it would lie anywhere else —
validation checks declared compatibility, and the declarations are the contract.

## Validation

Validation is the engine's open. Opening a table hands the engine the declared
identifiers, the engine compares them with the stored ones, and any divergence —
payload, encoding, fingerprint, order, kind — fails immediately and loudly before
a row is touched. Nothing is scanned and nothing is deserialized. The check
cannot be skipped or forgotten, because it is not a step performed before use; it
is the act of opening.

The engine cannot judge absence, so the table layer adds one rule of its own.
Under versioned names a missing table is ambiguous: never created, or existing
under another version. Ordinary access to a logical table therefore requires that
the requested version is the only version of it present — a check over the
engine's table names alone, reading no data. An older sibling means a migration
is pending; a newer sibling means this build is stale; both fail loudly instead
of silently starting empty beside orphaned data, or writing into a version
another build has moved past. Only when no version exists is absence the ordinary
new-table or not-found outcome. This name scan is the one remnant of a catalog: a
view computed from names the engine already stores, never a record kept beside
them.

## The migration contract

The library detects incompatibility; the application migrates. The user's side of
the contract is small: bump the table version when the persistent table schema
changes, keep storage-identity fingerprints honest, keep each table's order
stable and total, and perform migrations by hand. Because versions are spelled
into names, the old and the new physical table coexist for the duration: a
migration reads the old shape and writes the new, across as many transactions as
the data requires, and ends with a cutover that completes the copy and deletes
the old table. A crash at any point leaves both versions present, which the
absence rule reports as a pending migration on the next ordinary open —
resumable, never silent. The migration path is the one deliberate exception to
the only-one-version rule, since coexistence is precisely what it exists for. The
library never invents the mapping from old rows to new, because only the
application knows what its old data means.

Managed, in-library migration is deferred. When it arrives, it hooks at exactly
this detection point, and the detection contract above does not change.


## Outstanding questions

### Design decisions to make

- **The identifier grammar.** The spelling of the versioned table name and of the
  identity-bearing type names is persistent format in its own right. What its
  components are, in what arrangement, and how a future schema component would be
  added without re-spelling existing identifiers must be decided once and then
  held stable.

- **Eager startup validation.** The engine validates at every open, so a table is
  never used unvalidated; drift in a rarely-opened table still surfaces late.
  Whether to additionally open every known table once at startup, and how tables
  would be registered for that pass given the language offers no global registry
  of table definitions, remains open.

- **Non-unique table kinds.** Whether multimap or index kinds are offered, and
  whether the unique kind can do anything to reject an order that equates
  distinct logical keys, given that an order's equality relation cannot in
  general be proven from outside.

- **Whether the encoding default order remains permanent sugar.** Keeping a
  codec's comparator as a reusable default is convenient, but whether it stays a
  first-class part of the design or is eventually folded away in favor of
  always-explicit table orders is undecided.

- **Where a table with an unorderable key fails.** A table that keys on a value
  with no total order available or supplied must fail when the table is defined,
  not when data is touched; making that failure's location predictable and its
  message clear is a design obligation not yet pinned down.

### Research questions to resolve

- **What the engine exposes at mismatch and enumeration.** Establish whether the
  engine's mismatch failure carries the stored identifiers structurally, so a
  drift report can say which component changed and a migration tool can read the
  stored schema before opening; whether stored identifiers can be read without a
  typed open at all; and what enumerating table names costs on the ordinary open
  path, since the absence rule runs there.

- **table name limits.** Establish whether the engine bounds table-name.

- **Migration cutover atomicity and size.** Confirm that one write transaction
  can complete a copy and delete the old physical table atomically at realistic
  sizes, and establish where transaction-size limits force incremental batches —
  which coexistence under versioned names is designed to make safe.

  - **Engine transaction-size limits.** Measure or
  document the engine's current limits so the boundary between storing a value as
  one record and paging it into a separate layer can be set on evidence rather
  than assumption.