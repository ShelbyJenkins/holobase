# RedbDber Table Design


## Table identity: a versioned persistent name







## The schema lives in the engine's identifiers

For each table redb stores: the table's name, its kind, and the names of its key and its value.

RedbDber places its schema into those slots. Nothing is stored beside the data. 

The cost is stated plainly. The identifiers form a small grammar, and that
grammar is itself persistent format: its spelling must stay as stable as any
serialized layout, and adding a schema component later means extending the
grammar compatibly. 

And because the engine's check is string equality, a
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