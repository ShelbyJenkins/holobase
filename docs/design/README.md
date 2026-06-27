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

- redb types, guards, table definitions, lifetimes, and errors do not appear in the
  public API.
- Every application table records an independent schema version.
- By default and where possible the implementation is zero-copy.
- Reads return referenced data that must be cloned or dropped before writes are possible.
- Compile time safety for table, key, and value definitions and migrations.


## Authority model

The redb file is authoritative for all records managed by RedbDber. There is no
second project-owned journal or metadata file.

redb owns its physical file format and recovery behavior. RedbDber owns:

A valid redb file is not automatically a valid RedbDber file. An existing redb file
that contains tables but lacks the RedbDber marker is rejected rather than adopted or
modified.


## Public data model

An keys and values implement their respective traits. The declaration provides:

- The associated logical key type.
- A non-empty table name.
- A schema version.

The table name is persistent identity, not a Rust implementation detail. Table names
are global within one database.

Rust type names are not persisted as schema identity. Moving a type between modules
or renaming the Rust type does not change the database format when its explicit table
name, schema version, and serialized representation remain compatible.

## Database lifecycle

`Db` opens or creates a database at a caller-provided path. Choosing a filename in
the current working directory is application policy and is not part of the library
API.

Opening a new or empty redb file initializes the RedbDber metadata and table catalog
in one write transaction. Opening an existing RedbDber file validates the marker,
the crate version and internal table inventory before the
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

A table schema version begins at 0 and only moves forward. It changes when the
serialized key or record representation changes, when field meaning changes in an
incompatible way, or when another table-local invariant changes. Merely refactoring
Rust code without changing persistent meaning does not require a schema bump.

## Transaction model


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

 
