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

## Migrations

Applications own migrations between table versions. RedbDber can detect an incompatible table definition, but it cannot infer how old data maps to a new logical schema or comparator.

A migration normally:

1. opens the old physical version using the old Rust declaration and schema;
2. creates the new physical version using the new declaration and schema;
3. reads, transforms, and copies records in application-controlled batches;
4. commits the new data successfully;
5. removes the old physical table only after the application has established that the migration is complete.

The version number itself performs none of these operations. It merely lets both physical tables coexist under stable, explicit names while application code carries out the migration.

Batch size should be chosen from measured redb transaction behavior rather than an assumed universal limit. Establishing practical transaction-size guidance remains a research and benchmarking task.


 
