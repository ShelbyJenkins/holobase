# Design starting point: source-bound managed indexes

## Purpose and boundary

RedbDber currently implements typed storage through the table layer. It can encode, validate, compare, and retrieve complete logical values from ordinary and multimap tables.

It does not currently implement managed records, maps, indexes, database catalogs, or index maintenance. The next design problem is therefore not “how do we build the entire database layer?” It is narrower:

> How does a managed index bind itself to one source member of a stored record and establish everything needed to maintain and query that index, without requiring unrelated generated items in the record's inherent namespace?

This document describes that problem and the implementation beneath it. It does not decide whether the binding is represented by a public value or type, hidden generated code, a schema declaration, or another mechanism.

## Current implemented foundation

### Structural records

A record can be declared with the existing attribute:

```rust
#[redbdber::redbdber]
struct User {
    email: String,
    group_id: u64,
    nickname: Option<String>,
}
```

For a structural record, the macro currently generates:

- rkyv archive, serialization, and deserialization implementations;
- the archived-layout admission contract;
- structural archived comparison;
- the standalone `Storable` implementation;
- persistent structural schema metadata.

It does not generate field descriptors, field marker types, an index schema, associated field constants, or public field projections.

For a derived record, its root storage contract is effectively:

```text
Input     = User
Owned     = User
View<'a>  = &'a Archived<User>
Bytes     = serialized rkyv archive
```

New values enter the system as owned `User` values. Stored records can be read as validated `Archived<User>` views without reconstructing the complete owned value.

This behavior is generated in [redbdber-derive](/workspaces/project-mono-repo/redbdber/crates/redbdber-derive/src/lib.rs:691).

The current macro rejects lifetime, type, and const generics for archived structural roots. The initial source-binding design can therefore assume concrete record declarations and member types.

### Persistent schema

Every logical value has one unified `Schema`. Named record fields appear as:

```rust
Schema::Fields(&[
    SchemaEntry {
        name: "email",
        schema: String::SCHEMA,
    },
    // ...
])
```

A `SchemaEntry` contains only:

```text
canonical field name
nested logical schema
```

It does not contain:

```text
the source record type
the concrete Rust field type
an owned-record accessor
an archived-record accessor
a standalone field codec
```

The schema is persistent, erased metadata. It can answer “this stored structure has a member named `email` with this logical schema,” but it cannot bind that metadata to extraction or query behavior for the actual member declared by `User`.

That distinction is central to this design. The current schema implementation is in [schema.rs](/workspaces/project-mono-repo/redbdber/crates/redbdber/src/logical/schema.rs:11).

Structural record type names are intentionally absent from schema identity. Two distinct Rust record types with the same declared structure can have the same schema identity. Schema compatibility therefore cannot be used to reconstruct or infer a concrete Rust record type.

### The `Storable` root contract

`Storable` defines one complete standalone table-column contract:

- `SCHEMA` provides persistent logical identity.
- `Input` is the logical input accepted by writes and point lookups.
- `Bytes` is the encoded representation supplied to redb.
- `View` is the validated logical view over stored bytes.
- `Owned` is the reconstructed owned result.
- `cmp_view` defines persistent total ordering.
- `fixed_width` optionally constrains the encoded width.

Range bounds use values that borrow the key's `Input`. Choosing a physical key contract therefore also chooses the low-level query input accepted by the current table layer.

The existing `String` and `str` contracts show why this distinction matters. They share persistent schema, bytes, views, owned results, and ordering, but their `Input` types are `String` and `str` respectively. A source member declared as `String` does not by itself decide which of those standalone key contracts and query inputs an index should expose.

The implementation is in [storable.rs](/workspaces/project-mono-repo/redbdber/crates/redbdber/src/logical/storable.rs:57).

Comparator equality, rather than byte equality or Rust `Eq`, defines the identity of a table key or multimap member.

A type being legal inside an archived record does not automatically make it a standalone `Storable` root. These are separate capabilities:

- `RkyvAdmitted` allows a type to occur inside an archive.
- `ArchivedOrd` allows archived occurrences to participate in structural comparison.
- `Storable` allows a type to be an independent table column.

For example, `Option<T>` can occur inside a derived record and can participate in archived comparison, but general `Option<T>` is not currently a standalone `Storable` root.

Consequently, not every record field is automatically indexable.

### Typed tables

The table layer already provides the physical primitives needed by indexes.

| Logical object | Existing physical primitive |
|---|---|
| Primary record map | `TableDefinition<PrimaryKey, Record>` |
| Unique index | `TableDefinition<IndexKey, PrimaryKey>` |
| Non-unique index | `MultimapTableDefinition<IndexKey, PrimaryKey>` |

`TableIdentity` supplies a stable application name and nonzero physical version. The physical redb name is encoded as:

```text
{name}:v{version}
```

A typed table open validates:

- the physical name;
- ordinary versus multimap kind;
- the key schema identity;
- the value or member schema identity.

Ordinary and multimap definitions are implemented in [table.rs](/workspaces/project-mono-repo/redbdber/crates/redbdber/src/logical/table.rs:340).

Table reads return guarded accessors. For a derived record, calling `view()` produces a validated `&Archived<Record>`. This is the representation index maintenance receives when extracting a key from an existing row.

There is currently no managed database or transaction facade above these tables. Table opening remains crate-private and directly receives a redb write transaction.

## Intended managed-index model

A managed map has a primary key type `K` and record type `R`:

```text
K -> R
```

An index targets one direct named member of `R`. The source member has a declared Rust type, but that fact alone does not determine the public index-key or query API.

The index also has a standalone physical key contract. That contract supplies the schema, encoding, and ordering used by the index table. Its Rust type may be the same as the source member type, but equality between those types is not a requirement established by the current layer.

A unique index stores:

```text
IndexKey -> K
```

A non-unique index stores:

```text
IndexKey -> {K}
```

Index entries contain primary keys, not copies of records. An indexed read obtains one or more primary keys and joins those keys back to the primary table.

Managed insert, update, and removal will eventually maintain the primary table and every registered index inside the same redb write transaction.

Index equality comes entirely from the physical key contract's standalone `Storable` comparator:

- a unique index permits at most one primary key for each comparator-equivalent index key;
- a non-unique index groups comparator-equivalent index keys together;
- byte-distinct encodings that compare equal are the same index key.

The declaration must establish how the source member yields zero or one physical keys. The physical key contract, once chosen, must not be contradicted by separate codec, schema, comparison, or query definitions.

## The missing source binding

Generic index code needs one coherent declaration that connects:

```text
the source record
one member actually declared by that record
the member's canonical persistent identity
extraction from a new owned record
extraction from an existing archived record
the standalone physical index-key contract
the accepted query input
```

These are related facts, but the design has not decided which relationships must appear in Rust's public type system. Some may be encoded by generated implementation details or validated while constructing or opening the complete database schema.

The source member type, physical key type, and query input type are distinct design concepts. They may coincide for a simple field, but the design must not assume that they always do.

For an `email: String` member, using `String` as the physical key remains possible. It does not follow that the declaration must expose an object parameterized by `User` and `String`, or that lookup must accept an owned `String`.

For a `nickname: Option<String>` member, a sparse index could use `String` as its physical key and emit no key for `None`. That possibility demonstrates why the source member type cannot automatically be treated as the physical key contract.

The binding must prevent a declaration from silently referring to a member of the wrong record. It must also keep the canonical name and both extraction paths aligned so that metadata cannot name `email` while maintenance reads `group_id`.

The physical key contract must determine one schema, codec, comparator, and set of accepted query inputs. Maintenance and query code must agree on that contract.

## Why ordinary Rust field syntax is insufficient

Rust does not treat a field path as a first-class value.

This is not an expression that can be passed to a function:

```rust
User::email
```

A field also cannot be named as a type. Generic code cannot ask the compiler for “the member named `email` on `User`” or derive its behavior without some generated expression, generated representation, or enclosing schema expansion.

Rust reflection does not provide a runtime or compile-time field registry containing typed accessors.

A procedural macro can inspect the record declaration and generate the missing behavior. The generated artifacts may live in several places:

- in the record’s inherent namespace;
- behind one or more traits;
- in a generated companion type;
- in a generated module;
- as field marker types;
- inside an inline selector macro expansion;
- inside a generated database schema declaration.

The design problem is therefore not eliminating all generated artifacts. It is deciding which artifacts exist, where they belong, and how much of them become application-visible API.

## Why the existing schema is insufficient by itself

The current `Schema` solves persistent description, not source binding or extraction.

Given:

```rust
SchemaEntry {
    name: "email",
    schema: Schema::Leaf("string"),
}
```

generic Rust code still cannot bind that entry to the actual `email` member declared by `User`.

The schema also has no behavior for extracting the member from either form of the record.

Looking up a schema member by string would move errors from compilation to runtime and would permit names and extraction behavior to disagree.

A design may need two conceptual layers:

- erased persistent schema metadata for validation and catalogs;
- behavior or evidence for binding and operating on a source member.

They may be generated from the same source declaration, but they serve different purposes. Whether the second layer is public and strongly typed, private generated code, or part of a larger schema expansion remains open.

## Owned and archived extraction

Index maintenance must derive the same logical key from more than one record state.

| Operation | Available record representation |
|---|---|
| Insert a new record | `&R` |
| Replace with a new record | old `&Archived<R>`, new `&R` |
| Remove a record | `&Archived<R>` |
| Backfill an index | `&Archived<R>` while scanning the primary table |
| Verify an index | archived primary rows and standalone index-key bytes |

For an insert, reading `user.email` from `&User` is straightforward.

For removal or backfill, the library should not need an owned `User` merely to discover its old email address. The stored representation is already a validated `Archived<User>`, so index maintenance needs either archived extraction or a deliberate rule that the complete record is deserialized first.

The current storage design favors validated archived access and incremental work. Requiring full deserialization would be a meaningful performance and API decision, not a neutral implementation detail.

Extraction alone does not finish the conversion. The source member's archived representation and the physical index key's standalone representation are not generically interchangeable.

For example, a `String` inside an rkyv archive uses an archived string representation. Standalone `String` storage accepts its own `Input` and stores raw UTF-8 bytes.

The design must define how both record states produce the same physical key behavior:

```text
owned source member    -> zero or one standalone index keys
archived source member -> the same zero or one standalone index keys
```

The output must use the schema, encoding, and comparator of the chosen physical key contract. The implementation may deserialize, support direct archived conversion, generate source-specific conversion, or constrain eligible bindings. This brief does not choose among them.

## Record capability versus general `Storable`

`Storable` alone is too broad to describe a managed record.

A general `Storable` type can have arbitrary `Input`, `Owned`, and `View` types. For example, a borrowed native root may not have:

```text
Input = Self
Owned = Self
View = &Archived<Self>
```

The structural derive currently does have those relationships.

A future managed layer must either preserve the relationship between a structural record's owned and archived forms or deliberately deserialize before extraction. Generic index code cannot otherwise assume that `R::View<'_>` supports member-level archived access.

This capability may be generated by the existing macro, inferred through another abstraction, or encoded by a schema declaration. The required behavior matters more than its eventual representation.

## Standalone indexability

A member occurring in a record proves only that its source type is admitted into the archive.

The physical index key requires more:

```text
a standalone schema
a standalone codec
a standalone total comparator
eligibility as a physical table key
```

Under the current layer, the chosen physical key type must implement `Storable`.

This distinction has several consequences:

- A member can be legal in a record while no valid index-key binding exists for it.
- A direct identity binding requires the source member type itself to satisfy the standalone key contract.
- An optional member is legal in a record, while general `Option<T>` is not currently a standalone root.
- A sparse optional binding could use the inner type as the physical key and emit no entry for `None`.
- A dense optional binding would require a standalone optional key contract that does not currently exist.

Sparse semantics remain unresolved until the design defines absence, uniqueness, queries, and physical identity.

## Persistent identity requirements

Source-member binding is not only a Rust typing problem. It participates in persistent identity.

The intended index identity is derived from:

```text
source map physical identity
canonical source-field identity
independent index version
```

The chosen physical key's `Storable::SCHEMA` becomes the index table's key type identity.

The index kind determines the physical table shape:

```text
unique     -> ordinary table
non-unique -> multimap table
```

The existing design treats kind as validated metadata rather than part of the derived name. Changing an index between unique and non-unique should therefore locate the same physical identity and report a kind mismatch.

Renaming a selected field changes:

- the structural record schema;
- the canonical field identity;
- the derived index physical identity.

The canonical member identity and both extraction paths must originate from one coherent declaration. Allowing callers to supply these pieces independently could create a valid-looking index whose catalog says `email` while maintenance actually reads `group_id`.

The source binding must therefore be generated, sealed, validated as a whole, or otherwise protected from inconsistent safe construction.

Object addresses must not contribute to persistent identity. Equivalent declarations must remain equivalent regardless of where their values are allocated.

## Namespace and visibility problem

Generating inherent constants such as:

```rust
User::__redbdber_field_email
User::__redbdber_field_group_id
```

has several costs.

The constants participate in Rust name resolution even when marked `#[doc(hidden)]`.

They can collide with application-authored associated items.

They expose the macro’s generated naming convention.

They may appear in IDE completion and compiler diagnostics.

Public members require some usable binding mechanism if index declarations in other modules may target them. Any public generated artifact then becomes part of an externally visible API surface.

Every named field receives an associated item even when the record is never indexed.

A reserved prefix reduces accidental collisions but does not create a namespace that Rust reserves for the library.

Moving the artifacts behind a trait, companion schema type, generated module, marker types, or a macro expansion changes these costs but does not make them disappear. Any candidate representation must be evaluated for:

- name collisions;
- documentation exposure;
- visibility leaks;
- semver surface;
- discoverability;
- diagnostic quality;
- ability to name private field types;
- usability from the scopes where the original field is accessible.

Generated source binding must not make a private member or private member type usable from a scope where ordinary Rust code could not access it.

## Heterogeneous member behavior

One record usually has members of different source types, and its indexes may expose different physical key and query contracts.

An erased catalog can describe and iterate the complete database declaration, but erasure alone cannot provide type-specific query checking.

The design must explain how an erased catalog coexists with the information needed by individual index operations. That information could remain in public types, generated call sites, private implementations, or another representation.

Any conversion between erased metadata and index-specific behavior must preserve persistent identity. It must not rely on object addresses or unchecked downcasts supplied by application code.

## Ownership of index declarations

The current intended design treats an index as a property of a managed map, not an intrinsic property of a Rust record.

The same `User` type may be stored in multiple maps with different index sets or index versions.

The design must distinguish the structural fact that `User` declares an `email` member from the map-specific policy that indexes that member.

Map-specific policy includes the source map, unique or non-unique kind, index version, and any sparse behavior.

These responsibilities may be represented together in generated code, but the record type must not acquire one global index policy. Coupling a record declaration to a single database layout would prevent independent maps from choosing different indexes or versions.

## Requirements already implied by the intended design

The following requirements are independent of source-binding syntax:

- Indexes target direct named structural members.
- Each indexed record contributes at most one key to a given index.
- Nested paths are not selected.
- Composite indexes are outside this design.
- Collections are not expanded into multiple entries.
- Computed keys, normalizers, and custom extraction closures are outside this design.
- Index declarations belong to the complete authoritative map declaration.
- Indexes cannot be enrolled later through an imperative side channel.
- Unique and non-unique indexes use ordinary and multimap tables respectively.
- Index entries refer to primary keys rather than copying records.
- Primary and index mutations happen in one redb transaction.
- Existing physical objects are rejected on name, kind, or schema mismatch.
- redb types remain outside the eventual public managed API.

These constraints apply regardless of where the source binding or key behavior is represented.

## Acceptance criteria for candidate designs

A candidate representation should make all of the following demonstrably true:

- A declaration targeting `User.email` cannot silently target another member or another record.
- The relationship among `User`, the source `String` member, the physical key contract, and the query input is explicit.
- Owned extraction, archived extraction, physical encoding, comparison, and queries agree on that relationship.
- Application code does not construct or synchronize those pieces independently.
- A binding cannot be attached to a map storing the wrong record.
- An invalid physical key contract is rejected at compile time where practical and otherwise before the index is used.
- Unique and non-unique indexes can use the same source-binding semantics.
- Safe application code cannot pair one member's name with another member's extraction behavior.
- Owned and archived extraction produce the same logical key result.
- Both extraction paths produce exactly the standalone encoding expected by the physical index table.
- Index equality follows the physical key's `Storable::cmp_view`, not byte equality.
- Source-member visibility is not broadened.
- Generated names do not occupy the record's inherent namespace unless that cost is explicitly accepted.
- The same record can be used by multiple map declarations without inheriting one global index policy.
- Lookup and range APIs accept only inputs allowed by the chosen query contract.
- An erased catalog can validate the complete database declaration without losing the index-specific behavior needed later.
- Persistent identity does not depend on addresses, compiler-generated type names, or toolchain layout.
- Renaming a targeted member has an explicit and predictable compatibility consequence.
- No redb types leak through the eventual public API.

## Scope left for later design

This brief does not decide:

- the concrete Rust syntax for declaring records or indexes;
- database create/open/open-or-create behavior;
- transaction wrapper types;
- index backfill and migration scheduling;
- verification and repair algorithms;
- orphaned physical-index handling;
- batch sizes;
- uniqueness-failure rollback behavior;
- dangling primary-key reference handling;
- final physical index-name framing;
- the public indexed-read iterator API.

Those later designs will depend on the source binding and physical key contract, but they do not need to be solved before candidate representations can be evaluated.

## Compact statement of the problem

Declaring an index for a record member must bind the index to that exact source member and deterministically establish its extraction, persistent identity, standalone key behavior, and accepted query input.

The design must decide which relationships are represented in Rust's public type system, which remain hidden in generated code, and which may be validated during schema construction or database opening. It must do so without requiring generated items in the record's inherent namespace.

## Design decisions to make

- How is the exact source member identified?
- Which relationships are enforced by Rust types, which are sealed in generated code, and which are validated when the schema or database is opened?
- How is the source member type related to the physical key contract?
- How is the query input related to the physical key contract?
- How do owned and archived extraction remain consistent?
- How are extracted values converted into the physical key's standalone encoding?
- Which source members and key mappings qualify for indexing?
- What are the exact sparse optional semantics?
- Where do generated artifacts live, and which are public API?
- How does generated visibility follow source-member visibility?
- How does index-specific behavior coexist with an erased database catalog?
- Must declarations be usable in `const` or `static` contexts?
- Can record binding and database schema generation be provided by separate mechanisms?
- What diagnostics appear for nonexistent, private, wrong-record, or invalid-key declarations?

## Research questions to resolve

- Which relationships can current stable Rust express without inherent generated items?
- Which archived source representations can be converted to existing standalone key encodings without deserializing?
- Which declaration forms preserve private-type visibility across module boundaries?
- Which parts of the current table API constrain constant or static index declarations?
