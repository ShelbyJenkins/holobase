# Holotype design

## Purpose

Holotype is a typed persistence layer over redb. It gives an application a record API, explicit transactions, project-owned codecs, structural comparison, and persistent compatibility checks without exposing redb types through the public API.

The crate is not a relational database, object mapper, or query engine. redb remains the storage engine and owns the physical file format, B-tree storage, ACID transactions, crash recovery, and MVCC. Holotype defines the logical data model, the comparator contract, the persistent identities supplied to redb, and the Rust API used by an embedding application.

The implementation baseline recorded for this design is Rust 1.96.0 with the 2024 edition and redb 4.1.0. No nightly-only behavior is part of the design.

todo: rewrite the baseline above, the code now uses redb 5.0.1.

## Goals

- redb types, guards, table definitions, lifetimes, and errors do not appear in the public API;
- reads remain borrowed or by-value where the encoded representation permits it;
- archived reads support validated, zero-copy, incremental access without reconstructing an owned value;
- table, column, codec, and comparison contracts are checked before existing records are interpreted;
- table and column definitions receive compile-time checking wherever Rust's type system can express the requirement.

## Authority model

The redb file is authoritative for every record managed by Holotype. There is no second project-owned journal or external metadata file. redb owns physical recovery, while Holotype owns the logical format layered on top of the file.

A valid redb file is not automatically a valid Holotype file. An existing file that contains tables but lacks the Holotype database marker is rejected rather than adopted or modified implicitly.

## Logical model

Every standalone column type implements `Storable`. That contract provides one logical schema, one deterministic codec, and one persistent total comparator.

The logical schema records complete stored structure together with occurrence-level comparison metadata. Comparison follows resolved local precedence, defaulting to declaration order, while fields marked as payload remain stored but do not participate in their enclosing comparison.

The rendered schema is wrapped once as `{SCHEMA_ID:...}`. The same identity and the same `ValueBytes` adapter are used for ordinary values, ordinary-table keys, multimap keys, and multimap members. A column's role determines whether redb invokes the comparator; it does not select another codec, schema, identity, or adapter.

Structural root identities omit Rust type names. Nominal root newtypes deliberately include their stable wrapper name and delegate encoding and comparison to their inner root.

Table names are persistent application identity, not Rust implementation detail. They are global within one database and include an explicit application-controlled version.

The schema language and its compatibility rules are defined in [schema.md](schema.md). Storage, comparison, archived admission, and table behavior are defined in their corresponding documents rather than redefining that grammar.

## Database lifecycle

`Database` opens or creates a database at a caller-provided path. Choosing a filename or current-working-directory policy belongs to the application, not the library. One authoritative database declaration owns the complete set of managed maps and indexes.

The API provides create-new, open-existing, and open-or-create constructors so an application can distinguish an expected new database from a missing or incompatible existing database.

Opening checks inexpensive database and table-catalog invariants. It does not scan or decode every application record. Stored records are validated when they are read, while table kind and logical schema identity are checked before record access.

## Table creation and validation

A table is created only when no physical table with the requested name exists. An existing physical table is opened only when its kind and required column type names match the requested typed definition.

The validation boundary is deliberate: a changed Rust declaration is not assumed to describe existing bytes or an existing B-tree comparator. A mismatch returns an error rather than creating a replacement table, guessing a migration, or silently reinterpreting data.

See [map.md](map.md) for naming, versioning, iteration, and migration behavior.

## Transaction model

Holotype exposes project-owned transaction and record abstractions while redb supplies ACID behavior and MVCC underneath them.

A read view borrows from storage owned by its transaction. The view must be cloned into its owned representation or dropped before an operation that requires conflicting mutable access. Writes become visible to later transactions only after commit; aborting or dropping an uncommitted write transaction does not publish them.

Codec, validation, and logical errors are reported by the Holotype layer before a view is exposed. The narrow redb trait callbacks that lack an error channel are isolated behind the internal byte adapter.

## Compatibility model

Compatibility has two related parts:

- the unified schema identity detects changes to stored structure and schema-recorded comparison metadata;
- schema-independent codec and comparator algorithms are persistent format rules and cannot change for existing data without an explicit format migration.

Declaration order, field and variant names, payload markers, nominal wrapper names, and non-default resolved precedence are represented by the logical schema. Explicit positions that resolve to declaration order are canonicalized away and therefore do not change identity.

Opening a typed table verifies its table kind and unified column identities before record access. Holotype does not infer migrations or silently upgrade existing tables.

## Invariants

- No redb type appears in a public function signature, trait bound, result, or error variant.
- Encoded bytes are deterministic for a given logical input and codec version.
- Every `Storable` root has one schema, one codec, and one comparator in every column role.
- Comparator equality defines logical key and multimap-member identity.
- Stored reads are validated before a logical view is exposed.
- A table name and version identify one physical table; incompatible definitions are rejected.
- Managed map writes update the primary row and every registered index in one transaction.
- Uncommitted writes are not visible to later transactions.
- Database-format, codec, table-kind, and logical-schema mismatches are rejected rather than guessed or silently upgraded.

## Design documents

- [schema.md](schema.md) defines the single logical schema language and `{SCHEMA_ID:...}` compatibility envelope.
- [storable.md](storable.md) defines codecs, views, root comparison, native formats, and the redb byte adapter.
- [orderable.md](orderable.md) defines comparator semantics, payload behavior, structural precedence, and ordered identity.
- [rkyv.md](rkyv.md) defines archived placement admission and runtime validation.
- [table.md](table.md) defines typed field selectors and the record-map and index-map declaration, enrollment, and query API.
- [map.md](map.md) defines physical tables, managed maps, indexes, validation, iteration, and migrations.

## Deferred design

The following work is outside the current design:

- an async facade and blocking-executor policy;
- automatic database-format, codec, or table-schema migrations;
- a public raw reserve-style insertion API;
- audited archived support for additional foreign containers beyond the documented admission floor.
