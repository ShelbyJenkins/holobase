# RedbDber design

## Purpose

RedbDber is a typed persistence layer over redb. It gives an application a record API, explicit transactions, and project-owned compatibility checks without exposing redb types through the public API.

The crate is not a relational database, object mapper, or query engine. redb remains
the storage engine and provides the physical file format, B-tree storage, ACID
transactions, crash recovery, and MVCC. RedbDber defines the logical database format
used by this crate and the Rust API used by an embedding application.

The implementation baseline for this design in June 2026 is Rust 1.96.0 with the
2024 edition and redb 4.1.0. No nightly-only behavior is part of the design.

## Goals

- redb types, guards, table definitions, lifetimes, and errors do not appear in the
  public API.
- By default and where possible the implementation is zero-copy.
- Reads return referenced data that must be cloned or dropped before writes are possible.
- Compile time safety for table, key, and value definitions.


## Authority model

The redb file is authoritative for all records managed by RedbDber. There is no
second project-owned journal or metadata file.

redb owns its physical file format and recovery behavior.

A valid redb file is not automatically a valid RedbDber file. An existing redb file
that contains tables but lacks the RedbDber marker is rejected rather than adopted or
modified.


## Public data model

Keys and values implement their respective traits.

The table name is persistent identity, not a Rust implementation detail. Table names
are global within one database.


## Database lifecycle

`Db` opens or creates a database at a caller-provided path. Choosing a filename in
the current working directory is application policy and is not part of the library
API.

Opening checks inexpensive catalog invariants:

Opening does not scan or decode every application record.

The api provides create-new, open-existing, and open-or-create constructors so user can handle failure in open-existing.

## Table creation and validation

Before creating or mutating a table, the storage core encodes the requested key and
record. It then reads the catalog entry in the same write transaction.

## Transaction model


## Compatibility model

Rust type names are normally absent from structural storage identity. Nominal
newtype wrappers deliberately include their wrapper identifier.

## Invariants

- No redb type appears in a public function signature, trait bound, result, or error
  variant.
- A key's encoded bytes are deterministic and define persistent key identity.
- Insert never replaces an existing record.
- Update never creates a missing record.
- Remove returns the value removed by the same write transaction.
- Uncommitted writes are not visible to future transactions.
- Codec, database-format, and table-schema mismatches are rejected rather than
  guessed or silently upgraded.

## Deferred design

The following work is intentionally outside the initial implementation:

- An async facade and blocking-executor policy.
- Ordered scans and a stable ordered-key contract.
- Public multimap support.
- Managed indexes and transactional index maintenance.
- Database-format, codec, and table-schema migrations.

 
