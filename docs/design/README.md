# RedbDber design

## Purpose

RedbDber is a small typed persistence layer over redb. It gives an application a
Serde-based record API, explicit transactions, and project-owned compatibility
checks without exposing redb types through the public API.

The crate is not a relational database, object mapper, or query engine. redb remains
the storage engine and provides the physical file format, B-tree storage, ACID
transactions, crash recovery, and MVCC. RedbDber defines the logical database format
used by this crate and the Rust API used by an embedding application.

The implementation baseline for this design in June 2026 is Rust 1.96.0 with the
2024 edition and redb 4.1.0. No nightly-only behavior is part of the design.

## Goals

- Application records and keys use Serde instead of implementing redb traits.
- redb types, guards, table definitions, lifetimes, and errors do not appear in the
  public API.
- One database file records its RedbDber format version and record codec.
- Every application table records an independent schema version.
- Reads and writes occur through explicit transaction wrappers.
- CRUD outcomes distinguish expected state such as not found or already exists from
  operational failures.
- Values returned to callers are owned and no redb borrow escapes the backend.
- The initial implementation stays small enough to audit and use as a building block
  for a larger project.

## Initial scope

The first implementation supports:

- Opening or creating one RedbDber database file at an explicit path.
- Single-value tables that map one encoded key to one encoded record.
- Exact-key get, insert, update, and remove operations.
- Reading through read transactions and reading or mutating through write
  transactions.
- Atomic writes across multiple application tables in one write transaction.
- A compile-time selected, file-wide record codec.
- Database-format, codec, and per-table schema validation.

The first implementation does not provide:

- An async API.
- Schema or codec migrations.
- Managed secondary indexes.
- Multimap tables.
- Ordered range queries or table scans as a public contract.
- Automatic created-at, updated-at, revision, or similar record fields.
- A default database path chosen by the library.

## Authority model

The redb file is authoritative for all records managed by RedbDber. There is no
second project-owned journal or metadata file.

redb owns its physical file format and recovery behavior. RedbDber owns:

- The marker that identifies a redb file as a RedbDber database.
- The RedbDber database-format version.
- The selected codec identity.
- The application table catalog.
- The serialized key and record bytes stored in application tables.
- The interpretation of operation outcomes and compatibility errors.

A valid redb file is not automatically a valid RedbDber file. An existing redb file
that contains tables but lacks the RedbDber marker is rejected rather than adopted or
modified.

## Layering

```text
application
    -> public API
        -> storage core
            -> redb backend
                -> redb
```

The public API owns `Db`, read and write transaction wrappers, record declarations,
operation outcomes, and project-owned error types.

The storage core owns encoding, table-catalog validation, logical CRUD semantics, and
translation between backend outcomes and public outcomes.

The redb backend is the only layer that depends on redb API types. It owns the
lifetime-heavy table operations and converts redb guards into owned bytes before
returning. Backend errors are wrapped behind project-owned errors before crossing the
backend boundary.

This boundary is architectural rather than cosmetic. Replacing or upgrading the redb
integration must not require application record types or callers to change merely
because a redb type or lifetime changed.

## Public data model

An application record implements one RedbDber record trait. The declaration provides:

- The associated logical key type.
- A stable, non-empty table name.
- A non-zero table schema version.

The record and key types implement Serde serialization and owned deserialization. The
key may also require ordinary ownership bounds needed by the result API, such as
`Clone`, but it never implements `redb::Key` or `redb::Value`.

The table name is persistent identity, not a Rust implementation detail. Table names
are global within one database and names beginning with the internal RedbDber prefix
are reserved. Renaming a table creates a different logical table and is a migration,
which is outside the initial scope.

Rust type names are not persisted as schema identity. Moving a type between modules
or renaming the Rust type does not change the database format when its explicit table
name, schema version, and serialized representation remain compatible.

## Database lifecycle

`Db` opens or creates a database at a caller-provided path. Choosing a filename in
the current working directory is application policy and is not part of the library
API.

Opening a new or empty redb file initializes the RedbDber metadata and table catalog
in one write transaction. Opening an existing RedbDber file validates the marker,
database-format version, codec identity, and internal table inventory before the
handle is returned.

Opening also checks inexpensive catalog invariants:

- Every cataloged application table has a corresponding physical redb table.
- Every physical application table has a catalog entry.
- Internal tables exist with the expected redb table types.
- No unsupported table kind is present.

Opening does not scan or decode every application record. Application table schema is
validated lazily when a record type first accesses that table because the database
handle does not own a global registry of every Rust record type in the application.

The api provides create-new, open-existing, and open-or-create constructors so user can handle failure in open-existing.

## Persistent layout

The logical schema is:

| Table | Key | Value / role |
|---|---|---|
| internal metadata | fixed keys | RedbDber marker, database-format version, codec identity |
| internal table catalog | application table name | table kind and table schema version |
| application table | encoded logical key | encoded application record |

Internal table names use a reserved prefix. Their key and value formats use a fixed,
crate-owned bootstrap representation that does not depend on the selected application
record codec. This allows the codec identity to be read and validated before any
application bytes are decoded.

The application table catalog is the logical authority for table existence and
schema. redb's own persisted table type information is an additional enforcement
layer, not a replacement for the catalog.

## Encoding

Exactly one application record codec is selected at compile time. The current crate
shape uses postcard by default and permits JSON as an alternative. Enabling no codec
or more than one codec is a compile-time error.

The selected codec applies to all application keys and records in the database file.
Its stable numeric identity is stored in internal metadata. A codec identity names an
exact persistent encoding contract, not merely a serializer crate name. A serializer
change that may alter bytes requires a new codec identity even when the human-readable
codec name is unchanged.

Codec identifiers begin at one. Zero is reserved as invalid or uninitialized and an
identifier is never reused for a different encoding contract.

Application values are serialized before entering the backend and decoded after
owned bytes leave the backend. Serialization failures occur before a table mutation.
Deserialization failures are data or compatibility failures; they are never reported
as not found.

## Key identity and ordering

A persistent key is identified by its encoded bytes. The same logical key must always
serialize to the same byte sequence. Application keys therefore must have deterministic
serialization. Types with unordered or nondeterministic serialization are not valid
persistent keys unless the application normalizes them before storage.

The private redb key wrapper orders encoded bytes lexicographically. It does not
attempt to deserialize application keys from redb's comparison callback. redb key
comparison cannot return a decoding error, so decoding during comparison would turn
corruption or incompatibility into hidden ordering behavior.

This byte ordering is an internal B-tree requirement, not a promise that iteration
matches the key type's Rust ordering. The initial API exposes exact-key operations
only. An ordered range API requires a separate ordered-key encoding contract rather
than retroactively interpreting arbitrary Serde bytes as order preserving.

If two application key values serialize to the same bytes, they are the same
persistent key. If one logical key can serialize to different bytes, lookups are not
well defined and the key type violates the storage contract.

## redb table types

Application tables use private redb key and value wrappers around encoded bytes. The
wrappers have project-owned redb type names prefixed with the crate namespace.

The persisted type names are derived from stable components:

- The RedbDber database-format version.
- The table name.
- The table schema version.
- The codec identity.
- Whether the bytes are a key or a record value.

The names do not include `std::any::type_name` output. A mismatch in these components
causes redb table opening to fail in addition to the explicit catalog validation.

The key wrapper compares raw encoded bytes. The value wrapper has no ordering
semantics and is decoded only after its bytes have been copied out of a redb guard.

## Table creation and validation

Application tables are created lazily by a write transaction.

Before creating or mutating a table, the storage core encodes the requested key and
record. It then reads the catalog entry in the same write transaction.

When no catalog entry exists, the write transaction creates the physical table and
catalog descriptor atomically. When a descriptor exists, its table kind and schema
version must match the record declaration before the application table is opened.

A read transaction never creates a table. Reading a table with no catalog entry
returns the normal not-found outcome. A catalog entry whose physical table is missing,
or a physical table whose redb type does not match its descriptor, is an invariant or
corruption failure rather than not found.

A table schema version begins at one and only moves forward. It changes when the
serialized key or record representation changes, when field meaning changes in an
incompatible way, or when another table-local invariant changes. Merely refactoring
Rust code without changing persistent meaning does not require a schema bump.

## Transaction model

RedbDber is synchronous because redb is synchronous. `Db` creates project-owned read
and write transaction wrappers.

Read transactions provide a consistent snapshot and may coexist with other reads and
a writer. redb permits only one active write transaction, so RedbDber does not add a
second writer lock or queue in the initial implementation.

A write transaction can read its current state, mutate multiple tables, and commit all
changes atomically. Commit consumes the transaction. Explicit abort is permitted, and
dropping an uncommitted write transaction does not publish its changes.

The initial implementation uses redb's default immediate durability and does not
expose durability tuning, savepoints, compaction, or repair controls through the main
record API.

Table handles and redb access guards remain scoped inside one backend operation.
Returned records are owned. No public value borrows from a transaction, table, or
memory-mapped database page.

An eventual async adapter must run these synchronous operations on bounded blocking
execution. A redb transaction, table handle, guard, or lock must not live across an
`.await` point.

## CRUD semantics

The initial API provides explicit operations rather than one ambiguous upsert:

- Get returns either a found record or not found.
- Insert writes only when the key is absent and otherwise reports already exists.
- Update replaces only when the key is present and otherwise reports not found.
- Remove returns the removed record when present and otherwise reports not found.

Expected database state is represented by operation outcome types, not errors.
Serialization, decoding, transaction, catalog, table, storage, and commit failures are
errors.

Read transactions support get. Write transactions support get, insert, update, and
remove so a caller can make decisions against the same transaction snapshot that will
be committed.

Found and removed values use a crate-owned result envelope rather than exposing a redb
guard. The envelope carries the logical key and decoded record. Its representation is
owned by RedbDber so real record metadata can be added later without making redb's
metadata or lifetimes public. The initial implementation does not invent timestamps,
revisions, or other metadata that the database does not maintain.

## Error model

Public errors are project-owned and include enough context to identify:

- The operation being attempted.
- The logical table name when applicable.
- The stage that failed, such as key encoding, table validation, record decoding, or
  commit.
- The underlying source chain when it can be retained without exposing a redb type in
  the public signature.

Compatibility failures are distinct from ordinary CRUD failures. They report stored
and expected database versions, codec identities, table kinds, or table schema
versions.

Errors from non-exhaustive redb enums are translated with a fallback so a redb update
does not require exhaustive public matching. Normal library paths return errors rather
than panicking or unwrapping redb results.

## Compatibility model

There are separate compatibility layers:

- redb owns physical redb file-format compatibility.
- The RedbDber database-format version owns internal metadata, catalog, wrapper, and
  wire conventions.
- The codec identity owns application key and record byte encoding.
- Each table schema version owns that table's application-level serialized shape and
  meaning.

The crate version is not itself an on-disk schema version.

A RedbDber database-format change increments the database-format version. A potentially
byte-changing serializer change receives a new codec identity. An incompatible record
or key change increments that table's schema version.

The initial implementation performs no migration. Any mismatch is rejected before
normal access to the affected scope. A database-format or codec mismatch rejects the
database. A table schema mismatch rejects access to that table. No code interprets
bytes using a nearby, guessed, or newer format.

Because this project starts without deployed database files, the first format can be
changed freely before release. Once a format is released, its identifiers and meaning
are permanent even if migration support is added later.

## Invariants

- No redb type appears in a public function signature, trait bound, result, or error
  variant.
- A database is used only when its RedbDber marker, format version, and codec identity
  match the running build.
- Every physical application table and catalog descriptor correspond one-to-one.
- A table is opened only after its stored schema matches the record declaration.
- Table creation and catalog registration commit atomically.
- A key's encoded bytes are deterministic and define persistent key identity.
- redb key comparison never deserializes application data.
- Insert never replaces an existing record.
- Update never creates a missing record.
- Remove returns the value removed by the same write transaction.
- Uncommitted writes are not visible to future transactions.
- Returned keys and records do not borrow from redb.
- Codec, database-format, and table-schema mismatches are rejected rather than
  guessed or silently upgraded.

## Deferred design

The following work is intentionally outside the initial implementation:

- An async facade and blocking-executor policy.
- Ordered scans and a stable ordered-key contract.
- Public multimap support.
- Managed indexes and transactional index maintenance.
- Database-format, codec, and table-schema migrations.
- Record metadata with defined semantics.
- Read-only database handles, maintenance APIs, compaction, repair, and backups.

 
