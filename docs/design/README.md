# Holobase design

## Purpose

Holobase is a typed persistence layer over redb. It gives an application a record API, explicit transactions, project-owned codecs, structural comparison, and persistent compatibility checks without exposing redb types through the public API.

The crate is not a relational database, object mapper, or query engine. redb remains the storage engine and owns the physical file format, B-tree storage, ACID transactions, crash recovery, and MVCC. Holobase defines the logical data model, the comparator contract, the persistent identities supplied to redb, and the Rust API used by an embedding application.

The implementation baseline for this design is Rust 1.92 with the 2024 edition and redb 5.0.1. No nightly-only behavior is part of the design.

## Goals

- redb types, guards, table definitions, lifetimes, and errors do not appear in the public API;
- reads remain borrowed or by-value where the encoded representation permits it;
- archived reads support validated, zero-copy, incremental access without reconstructing an owned value;
- table, column, codec, and comparison contracts are checked before existing records are interpreted;
- table and column definitions receive compile-time checking wherever Rust's type system can express the requirement.

## Authority model

The redb file is authoritative for every record managed by Holobase. There is no second project-owned journal or external metadata file. redb owns physical recovery, while Holobase owns the logical format layered on top of the file.

A valid redb file is not automatically a valid Holobase file. The Holobase database marker records the format and the name and version of the application's database. An existing file that contains tables but lacks the marker, or whose marker differs, is rejected rather than adopted.

## Logical model

Every standalone column type implements `Storable`. That contract provides one logical schema, one deterministic codec, and one persistent total comparator.

The logical schema records the complete stored structure. Comparison reads every field and follows declaration order, which the schema records too.

The rendered schema is the redb type name of a column. The same schema and the same internal byte adapter are used for ordinary values, ordinary-table keys, multimap keys, and multimap members. A column's role determines whether redb invokes the comparator; it does not select another codec, schema, or adapter.

Schemas omit Rust type names, so renaming a struct or an enum changes nothing. A newtype has the schema and the bytes of the type inside it.

Table names are persistent application identity. A table is stored under the name it is declared with, so renaming the declaration selects a different table. Names are global within one database and include an explicit application-controlled version.

The schema language and its compatibility rules are defined in [schema.md](schema.md). Storage, comparison, archived admission, and table behavior are defined in their corresponding documents rather than redefining that grammar.

## Database lifecycle

A database is opened or created at a caller-provided path. Choosing a filename or current-working-directory policy belongs to the application, not the library. One authoritative database declaration names and versions the database and owns the complete set of managed tables and indexes.

An exclusive open gives the file to one process. Separate functions create a new database, open an existing one, or do either, so an application can distinguish an expected new database from a missing or incompatible existing one. Another changes the stored indexes to match the declaration.

A shared open lets several processes read and write the same file. One function requires a prepared database. The other also creates a missing file or missing tables and recovers after a crash. An existing database can also be opened read-only, as a single snapshot.

Opening checks inexpensive database and table-catalog invariants, including table kind and logical schema identity. It does not scan application records, so it does not find damage in them. An explicit integrity check scans the whole file and compares the declared indexes with their records.

Dropping a database closes it and ignores errors. Closing it explicitly returns them. A read transaction keeps the file open until it is dropped.

## Table creation and validation

A table is created only when no physical table with the requested name exists. An existing physical table is opened only when its kind and required column type names match the requested typed definition.

The validation boundary is deliberate: a changed Rust declaration is not assumed to describe existing bytes or an existing B-tree comparator. A mismatch returns an error rather than creating a replacement table, guessing a migration, or silently reinterpreting data.

See [map.md](map.md) for naming, versioning, iteration, and migration behavior.

## Transaction model

Holobase exposes project-owned transaction and record abstractions while redb supplies ACID behavior and MVCC underneath them.

A read view borrows from storage owned by its transaction. The view must be cloned into its owned representation or dropped before an operation that requires conflicting mutable access. Writes become visible to later transactions only after commit; aborting or dropping an uncommitted write transaction does not publish them.

There is one write transaction at a time, across all processes that share the file. Starting one waits for the active one to end, unless the caller asks not to wait. A write whose change returns an error commits nothing.

A value that is too large, a key that is taken, and a unique value that is taken are reported as errors. Damaged data is not: reading or comparing malformed bytes panics. A field of a record is checked when it is read, not when the record is looked up.

## Compatibility model

Compatibility has two related parts:

- the unified schema identity detects changes to stored structure;
- schema-independent codec and comparator algorithms are persistent format rules and cannot change for existing data without an explicit format migration.

Declaration order, field names, and variant names are part of the logical schema. The names of structs, enums, and newtypes are not.

Opening a typed table verifies its table kind and unified column identities before record access. Holobase does not infer migrations or silently upgrade existing tables.

## Invariants

- No redb type appears in a public function signature, trait bound, result, or error variant.
- Encoded bytes are deterministic for a given logical input and codec version.
- Every `Storable` root has one schema, one codec, and one comparator in every column role.
- Comparator equality defines logical key and multimap-member identity.
- Stored data is validated before it is returned, one field at a time for records.
- A table name and version identify one physical table; incompatible definitions are rejected.
- Managed map writes update the primary row and every registered index in one transaction.
- Uncommitted writes are not visible to later transactions.
- Database-format, codec, table-kind, and logical-schema mismatches are rejected rather than guessed or silently upgraded.

## Design documents

- [schema.md](schema.md) defines the single logical schema language and its compatibility rules.
- [storable.md](storable.md) defines codecs, views, native formats, and the redb byte adapter.
- [orderable.md](orderable.md) defines comparator semantics, structural order, and ordered identity.
- [rkyv.md](rkyv.md) defines archived placement admission and runtime validation.
- [table.md](table.md) defines the table, index, and database declarations and how tables are read and written.
- [map.md](map.md) defines physical tables, managed maps, indexes, validation, iteration, and migrations.

## Deferred design

The following work is outside the current design:

- an async facade and blocking-executor policy;
- automatic database-format, codec, or table-schema migrations;
- a public raw reserve-style insertion API;
- audited archived support for additional foreign containers beyond the documented admission floor.
