# Holobase

Pending documentation tasks

- Document that key comparison intentionally performs full rkyv validation on both archives, and benchmark any proposed incremental-validation or caching design before changing that safe default.
- Rewrite the schema, rkyv, ordering, and storable design notes for the validated schema grammar, definition-qualified newtype identities, controlled admission mode, internal byte adapter, and checked fixed-width encodings.

Conditions in which it may panic

- Stored data is damaged.
- A database is opened with a list that has the same table twice. `database!` refuses such a list when compiling.
- A key or record is too large (2 GiB, or a text of 1 GiB in it) and the program is built with `panic = "abort"`.

Conditions in which a damaged file may end the program, which cannot be caught

- The program is built with `panic = "abort"`.
- redb panics again while it cleans up after a panic.
- redb follows a damaged page that points to itself until the stack is full.
- A damaged page number asks for up to 4 GiB of memory, and there is not enough.


