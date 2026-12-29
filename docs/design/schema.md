Holobase logical schema design

# Purpose

A schema describes the complete stored structure of one column type. Rendered as
text, it is the type name that redb stores with a table and compares when the
table is opened. A table therefore cannot be opened with a type whose shape
differs from what is stored.

The syntax is documented in the [schema module](../../crates/holobase/src/schema/render.rs).
This document explains what a schema records and why.

# One schema for storage and ordering

Comparison follows declaration order, and so does the stored structure. One
schema therefore covers both, and a column has the same schema in every role: an
ordinary value, an ordinary-table key, a multimap key, or a multimap member.

# What a schema records

- the names of fields and variants;
- their declaration order;
- the kind of every container, and the length of an array;
- the schema of every nested type.

Names are recorded because two fields of the same type would otherwise be
indistinguishable, and swapping them would look like an unchanged format.

The length of an array is recorded because it is part of the stored structure.
An array and a list compare by the same rule but are not interchangeable.

# What a schema omits

The names of structs and enums are omitted. Renaming one without changing its
declaration does not affect stored data.

A newtype has the schema of the type inside it. Wrapping a stored type in a
newtype, or removing the wrapper, does not affect stored data. It also means
that two newtypes around the same type are the same column type to the database.
Only Rust keeps them apart.

The type parameter of `PhantomData` is omitted because nothing of it is stored.

Indexes are omitted. They belong to the table and are part of its physical name.

# Requirements

Two different structures must never render the same text. Every nested schema
keeps its own delimiters, and names cannot contain the punctuation of the
grammar.

A schema is rendered when compiling, so an invalid one never reaches a database.

# Example

```rust
#[holobase]
struct MyStruct {
    time: u64,
    other: String,
}

#[holobase]
struct Mine {
    name: String,
    my_struct: MyStruct,
}
```

The schema of `Mine` contains the complete schema of `MyStruct`, but neither
type name:

```text
<(name:string),(my_struct:<(time:u64),(other:string)>)>
```

# Persistent compatibility

A changed schema is a migration boundary. Holobase rejects the mismatch when
opening an existing table; it does not infer how old bytes map to the new
declaration.

A schema is not the whole persistent format. The encoding of native types, the
rkyv configuration, and the comparison rules can change without changing any
schema. Such a change is incompatible with existing data and must advance the
Holobase format version that is stored in the database file.
