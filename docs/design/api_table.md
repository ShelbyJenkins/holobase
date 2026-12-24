Holobase record tables and indexes

# Scope and vocabulary

This design defines record-field selectors, per-table index enrollment, and
the compile-time evidence that connects them. The database declaration grammar
and the complete query surface remain open.

`RecordTable` is the public declaration and handle type, generic over the key
and record types. `RecordIndex` names the public surface of an enrolled index.
`Map` refers only to the internal `logical/map` layer beneath those APIs and
does not appear in a public signature.

They are constructed and validated during const evaluation and own physical naming. Each index identity is namespaced beneath its record table's physical identity and inherits that table's version, so enrollment has no per-index version.

# Record fields and selectors

```rust
#[holobase]
struct Human {
    #[holobase(unique, 3)]
    email: String,
    #[holobase(many, 1)]
    created: u64,
    #[holobase(many, 2)]
    updated: u64,
    #[holobase(payload)]
    photo: Vec<u8>
}
```

A field attribute declares the cardinality policy an index must use if a table
enrolls that field. It does not create an index. A record may back tables that
enroll none, some, or all of its attributed fields, and an unenrolled
attribute has no runtime cost.

Cardinality has one authority: `unique` or `many` appears only on the field.
Enrollment and query APIs derive cardinality from the selector and never
restate it.

A record declaration never supplies a table name, version, or primary-key
type. A record may back several tables and may also be reused as a key or value
elsewhere, so persistent table identity belongs to the database declaration.

# Database-declared enrollment

One authoritative database item contains every managed table. Each table has
one entry in that item, and its enrolled fields are edited locally within the
entry. An item macro expands the declaration because the entry must produce
type-level membership evidence as well as runtime values.

Each entry supplies:

- an entry name;
- the key and record types;
- the persistent table name and version;
- enrolled fields, named without cardinality. (why?)

The record macro supplies field evidence. The database declaration generates:

- one hidden marker type per table entry, carrying the key and record types,
  the validated table and index identities, membership implementations for
  enrolled fields, and the erased index catalog used by writes;
- the database type used to open storage, start transactions, and aggregate
  entries for open-time validation;
- one entry-named accessor whose return type carries the hidden marker.

The membership implementations and write catalog come from the same entry, so
compile-time evidence cannot drift from the indexes maintained at runtime.
Consumers declare no public marker ZSTs for fields, tables, or indexes and no
table identity types. They never spell or maintain the hidden entry marker,
which remains behind the accessor's inferred return type.

The database declaration uses one item-macro invocation; selectors and queries
use ordinary Rust APIs. Stable Rust has no compile-time registry across
independent declarations or crates, so the single database item is also the
only place to reject cross-table identity conflicts at compile time.

# Compile-time index evidence

The query type is determined by two independent facts:

- field evidence maps `unique` to at most one record and `many` to a set of
  records;
- entry evidence determines whether that table enrolled the field.

An indexed lookup fails during trait resolution when the table did not enroll
an attributed field, the field has no index attribute, or the selector belongs
to another record. A primary-key lookup returns at most one record regardless
of index enrollment.

Enrollment needs a per-table Rust type because traits are implemented for
types, not individual const values. Every consumer-spellable
`RecordTable<Key, Record>` type is shared by all tables with those parameters,
so it cannot distinguish their enrollment sets. Encoding membership only in a
constant produces a value-level fact that cannot participate in trait
resolution, leaving lookup validation to runtime. Encoding it in a type-state
constant would force the consumer to write an annotation containing every
generated marker type. A hidden entry marker in an accessor return type avoids
both costs.

The write path also needs a closed enumeration of enrolled indexes. Const
evaluation cannot build a heap-backed registry, so the catalog must use a
bounded array, a type-level structure, or generated static data. Const-created
function pointers to monomorphized projection and encoding functions allow
entries to be erased without allocation. The representation remains open.

# Validation and schema identity

Identity construction and value-level validation run during const evaluation;
runtime database operations do not. Const validation rejects invalid policy
values and capacity overflow when the chosen catalog representation is
bounded. The database macro rejects wrong-record enrollment, duplicate
enrollment, duplicate entry names, and duplicate or overlapping physical
identities across entries. Trait resolution rejects unsupported lookups.

Index attributes are not part of the record's stored schema. Adding, changing,
or removing one must not change `SCHEMA_ID`. Enrollment changes create or
retire physical index tables for that entry. Changing a field's cardinality
moves each enrolled index between the `single` and `multimap` physical
identities.

 

