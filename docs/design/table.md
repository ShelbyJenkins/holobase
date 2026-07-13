RedbDber Table Design

# redb tables

A redb table is a persistent B-tree identified by a name and table kind.

An ordinary table maps ordered keys to stored values:

```text
K -> V
````

A multimap table maps ordered keys to ordered sets of values:

```text
K -> {V}
```

RedbDber adapts its logical traits to redb's table interfaces:

* ordinary keys implement `Storable` and `Orderable`;
* ordinary values implement `Storable`;
* multimap keys and values both implement `Storable` and `Orderable`.

# Table identity: a persistent, manually created, name

On-disk physical tables and their logical counterparts in Rust’s type system are distinct entities that cannot be reliably associated procedurally. A schema generated solely from Rust types cannot distinguish between an absent table and schema drift caused by a change in the underlying code. If the stored type changes, the generated schema also changes, and the connection to the existing physical table is lost.

Therefore, to ensure that schema changes produce an error rather than silently creating a new table, *tables must be manually named.*

# Versioning

The physical table name combines the stable application name with an explicit version: The encoding of this name is persistent format and must be unambiguous.

```text
{name}:v{version}
```

This is strictly as a convenience. The version has no behavior beyond being part of the physical table name. RedbDber does not infer migrations, search for sibling versions, or treat the version as a migration state machine. Changing the version deliberately selects a different physical table.

# Validation

A tables definition includes:

* the physical table name
* the table kind
* the key's storage and ordering identities
* the value's storage identity and, for multimaps, its ordering identity

A table is created only when no physical table with the requested name exists.

A matching table name opens a table and the on disk key and values are compared with the defined key, value, ordering, or kind information, and differences create an error rather than a new table.

Renaming a nominal newtype changes its `STORAGE_ID`, so opening an existing typed
table through the renamed wrapper fails with a schema mismatch. Its bytes and,
for a key newtype, its `ORDER_ID` may remain unchanged.

# Migrations

Users are responsible for migration between table versions.

## Migrations

Applications are responsible for migrations between table versions.

We can detect incompatible table definitions but not infer how old data maps to a new schema.

A migration should consist of  opening the old version, using its old schema, opens the new version, using its new schema, transforms and copies the records, and removes the old table when migration is complete.

## Outstanding questions

### Design decisions to make

### Research questions to resolve

* Establish redb's practical transaction-size limits so migrations can choose
  evidence-based batch sizes.


 
