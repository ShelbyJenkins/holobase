Holobase record tables and indexes

# Scope

This design defines how tables, indexes, and the database are declared, and how
tables are read and written. Physical names and their validation are defined in
[map.md](map.md).

# Records

A record is an ordinary `#[holobase]` struct. It says nothing about tables,
keys, or indexes.

A record may back several tables and may also be used as a key or a field
elsewhere, so everything about a table belongs to the table's declaration.

# Table declaration

```rust
#[holobase]
pub struct Human {
    created: u64,
    email: String,
}

record_table!(u64, Human, pub Humans, 1, indexes(unique email, many created));
```

A table declares its primary key type, its record type, its name, its version,
and its indexes. The declared name is the persistent name, so renaming the
declaration selects a different table.

An index covers one direct field of the record. `unique` allows one record for
each value and `many` allows any number. Because this is part of the table, two
tables of the same record can index the same field differently.

# Database declaration

```rust
database! {
    pub AppDatabase<1> {
        humans: Humans<1>,
    }
}
```

One database item lists every managed table. Stable Rust has no compile-time
registry across independent declarations or crates, so this is the only place
where two tables with the same name and version can be rejected when compiling.

The declaration generates the database, its read transaction, and its write
transaction. Both transactions have one field for each table.

The name and version of the database are stored in the file. A file of another
database is rejected.

Stored tables that are not listed are left alone. Two versions of a table can
be listed together, which is what a migration needs.

# Compile-time index evidence

Each index is a function of its table, named after the field. A lookup by a
field without an index does not compile, because the function does not exist.

The declared cardinality determines what the function returns. A unique index
returns at most one record for a value, and a non-unique index returns an
iterator.

A table declaration fails to compile when an index names a field that the record
does not have, repeats a field, or has the name of a function that every table
already has.

# Reading

A read transaction is a snapshot of the whole database. All of its tables show
the same moment, and a table from another snapshot cannot be mixed in.

A lookup returns access to the stored bytes without decoding them. The caller
then chooses between a borrowed view and an owned value. A lookup by an index
returns the primary key and the record.

Ranges work on primary keys and on indexes, in both directions.

# Writing

Inserting requires that the key has no record. Replacing and removing report
whether the key had one. Inserting and replacing fail when another record has
the value of a unique field.

Every write changes the record and its index entries together. A refused write
changes nothing, and the transaction can continue. After a storage failure the
transaction can no longer be committed.

A write transaction reads its own changes.

There is no way to write a primary table without its indexes.

# Changing indexes

Indexes are not part of the record's schema. They are part of the table's
physical name, so a table whose indexes were changed in the code does not open.

Reconciling is an explicit way to open the database. It creates and fills the
new indexes and removes the others in one commit. It fails when a new unique
index finds two records with the same value.

Changing the cardinality of an index replaces it.
