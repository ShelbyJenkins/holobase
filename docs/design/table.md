RedbDber Table Design

# Table identity: a persistent, manually created, name

On disk, physical tables, and their logical Rust Rust type system counterparts are distinct entities that cannot be reliably joined procedurlarly. A schema generated procedurlarly solely from Rust types cannot differentiate between abscense of a table and schema drift from underlying code change: if what is being stored changes, the schema changes, and we lose the connection to the existing physical table. 

Therefore, to prevent schema changes creating a new table rather than error as it should: *tables must be manually named.*

# Versioning

We incorporate versioning into the naming schema as a convience to standarize, but it is not use as anything beyond an additional comparison value:

```test
{name}{version}
```

# Validation

# Migrations

Users are responsible for migration between table versions.


## Table Identity


## Outstanding questions

### Design decisions to make

### Research questions to resolve

- **Engine transaction-size limits.** Measure or document the engine's current limits so the boundary between storing a value as one record and paging it into a separate layer can be set on evidence rather than assumption.