# RedbDber table design

## redb tables

A redb table is a persistent B-tree identified by a physical name and table kind.

An ordinary table maps ordered keys to stored values:

```text
K -> V
```

A multimap table maps ordered keys to ordered sets of members:

```text
K -> {V}
```

RedbDber adapts both forms to one logical column contract. Every key, ordinary value, and multimap member implements `Storable`. `ValueBytes` supplies the same codec and the same `{SCHEMA_ID:...}` type name in every role.

Column role controls whether redb invokes comparison:

- an ordinary key is ordered;
- an ordinary value is not ordered by the table;
- a multimap key is ordered;
- a multimap member is ordered within the set under its key.

The role does not select a separate storage schema, ordering schema, or byte adapter.

## Logical identity

Comparator equality defines logical identity for ordinary keys and multimap members, even when encoded bytes differ. Payload fields can therefore vary without creating another logical ordered value.

An ordinary table contains at most one value for each comparator-equivalent key. A multimap contains at most one comparator-equivalent member under each logical key.

Payload remains part of the unified schema in every role. Marking or unmarking a field as payload changes the schema identity for an ordinary value column as well as for an ordered column, even though redb never compares ordinary values.

The physical representation retained for comparator-equivalent key bytes is not an application update channel. Applications that need payload replacement must follow the explicit remove-and-insert behavior described in [orderable.md](orderable.md).

## Table identity

On-disk physical tables and typed Rust declarations are distinct entities. They cannot be associated safely by deriving a table name only from the current Rust types: after a type changes, the newly derived name could make an incompatible existing table look absent and silently create a replacement.

Every table therefore has a stable, application-chosen name. The name is persistent identity and is global within one database.

The physical table name combines that stable name with an explicit version:

```text
{name}:v{version}
```

This encoding is persistent and must remain unambiguous.

The version is a naming convenience, not a migration state machine. RedbDber does not infer migrations, search sibling versions, or choose a version automatically. Changing the version deliberately selects a different physical table.

## Table definition

A typed table definition contains:

- the physical table name, including its explicit version;
- the table kind;
- the unified logical schema identity for each column.

For an ordinary table, the definition records one key identity and one value identity. For a multimap, it records one key identity and one member identity. The same `{SCHEMA_ID:...}` form is used for every column.

The declaration also supplies the Rust types through which application code encodes inputs, receives views, reconstructs owned values, and compares ordered roots. Those types do not replace the persistent physical name.

## Creation and validation

A table is created only when no physical table with the requested name exists.

When the physical name already exists, RedbDber opens it only after validating the table kind and every required column type name. Differences return a schema or kind error rather than creating a new table or reinterpreting its B-tree.

Validation occurs before application records are accessed. Opening a table does not require scanning and decoding every row; individual records are validated when read.

The following changes therefore prevent an existing table from opening through the changed declaration:

- a nominal newtype rename;
- a field or variant rename;
- a stored structural change;
- a declaration reorder;
- a payload marker change;
- a non-default local precedence change;
- a nested schema change;
- changing between ordinary and multimap table kinds.

Explicit positions that still resolve to declaration order do not change the canonical schema and therefore do not create a mismatch.

A schema match does not authorize changing a global codec or comparator algorithm. Such changes require an explicit format migration even when structural text remains unchanged.

## Iteration

Forward iteration follows the table's persistent comparator. Structural keys and multimap members therefore iterate by resolved field, variant, and nested comparison order.

Table iterators are double-ended. An application scans a complete table in reverse by consuming the back of the iterator rather than storing a descending comparator or maintaining a second table identity.

Range boundaries and cursor movement use the same logical comparator equality as lookup, insertion, and removal. Payload differences do not create additional boundary points.

## Managed database boundary

One authoritative database declaration owns the complete set of managed maps. A database definition describes that schema, while the runtime database is the transaction entry point.

A map definition binds one primary physical table to its complete registered index set. A map handle is the application-facing record API. Physical table definitions and handles remain reusable storage adapters beneath that boundary, but a managed map has no supported raw primary-table write path.

Map, index, and database definitions are immutable values rather than marker types. Their declared contents carry identity; their addresses do not.

Each map has a stable application name and nonzero physical version. Each index selects one direct record field and has an independent nonzero version. Callers select the source field in the authoritative declaration. They do not provide persistent field-name strings, projection closures, physical index names, or later enroll indexes imperatively.

The `#[redbdber]` macro emits a typed `Field<Record, FieldValue, Identity>` selector for every direct named field of a structural record. Its canonical name and its owned and archived projections come from the same source identifier. Selector visibility matches source-field visibility, so a database declaration may select a field only from a scope that can access that field and its value type. Constructing values through the hidden macro-support API is unsupported. The selector contract is defined in [field-selectors.md](field-selectors.md).

A selected field must have a valid binding to a standalone `Storable` index key. The key type's `Storable` implementation owns its schema identity, encoding, and total ordering; an index declaration does not redefine comparison.

Field indexes have these restrictions:

- only direct named structural fields are eligible;
- each participating record contributes at most one key;
- collections are not expanded into entries for their elements;
- nested paths and composite indexes are unsupported;
- computed values, normalization, and custom extractors are unsupported.

Renaming an indexed field changes both the record schema and the field-derived index identity. A unique index uses an ordinary physical table from field value to primary key. A non-unique index uses a physical multimap from field value to primary-key members.

Primary-key reads retain physical table semantics. Non-unique index reads return every matching primary row or a joining iterator, while unique index reads return at most one row. Index entries store primary keys as logical pointers to the primary table.

Insert, update, and remove maintain the primary row and every registered index in the same redb write transaction.

## Managed physical identity

An index physical identity is derived during const evaluation and stored by the index declaration. Its physical name concatenates the base map's complete physical name, a reserved library namespace, the generated canonical field name, the index type, and the independent index version:

```text
{map}:v{map_version}:index:{field}:{index_type}:v{index_version}
```

Changing one index version creates only that index's next physical table. Changing an index between unique and non-unique changes the index-type component and therefore creates a distinct physical identity.

Application-assigned table names exclude `:`, reserving derived namespaces for RedbDber. Derived index components must be nonempty ASCII without `:` and the complete name must fit the physical-name bound. Derived names never truncate or guess.

The authoritative database declaration rejects overlapping derived physical identities within its complete schema. Stable Rust cannot provide a global compile-time registry across unrelated macro invocations or separately compiled crates, so persisted catalog and typed-open validation remain runtime backstops.

## Migrations

Applications own migrations between table versions. RedbDber can detect an incompatible table definition, but it cannot infer how old data maps to a new logical schema or comparator.

A migration normally opens the old physical version using its old declaration, creates the new physical version using its new declaration, and copies transformed records in application-controlled batches. It commits the new data before removing the old physical table.

The version number itself performs none of these operations. It merely lets both physical tables coexist under stable, explicit names while application code carries out the migration.

## Design decisions to make

- Define the exact framing and reversible encoding for derived index physical names.
- Define how owned and archived field positions become standalone `Storable` keys, including the required relationship between a field value and `Storable::Input`.
- Define old-value extraction for update and removal.
- Define uniqueness-failure behavior within a larger write transaction.
- Define creation, backfill, verification, repair, drop, and orphan handling for indexes.
- Define sparse semantics for optional fields.
- Define corruption behavior for dangling primary-key references.
- Define the read-transaction and write-transaction map handle split.

## Research questions to resolve

- Measure transaction and batch sizes for migration and index backfill.
- Measure the cost of index verification and repair strategies.
