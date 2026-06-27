# RedbDber Logical Value Design

Status: design record — describes the final design of the logical value layer
Date: 2026-06-26
Baseline: `redb` 4.1.0, `rkyv` 0.8.16, Rust edition 2024

## Summary

The logical value layer treats redb as a byte store. Every logical value type is stored through one doc-hidden redb wrapper, `LogicalValueBytes<V>`, whose redb representation is always `&[u8]`. The logical type `V` owns the encoding, decoding, borrowed view type, owned result type, stable type name, and fixed-width metadata.

The central design decision is that redb does not decide the logical representation. Redb receives and returns bytes; `LogicalValue` translates between those bytes and logical Rust views.

Reads are zero-copy for borrowed byte-compatible views: `&str` (from `str` and `String`), `&[u8; N]` (from `[u8; N]`), and rkyv archived views (`&Archived<T>`). Rkyv archived views are admitted onto the direct path only for archived graphs that are proven byte-aligned at compile time, so redb's choice of byte placement can never make an otherwise-valid read fail. This compile-time admission gate is the core safety mechanism of the rkyv path and the principal subject of this document.

Scalar reads are allocation-free but not reference-based: their view type is the copied scalar value, such as `u64`. Writes are not zero-copy, because redb copies user-provided bytes into database pages, and rkyv-backed values serialize into a temporary byte carrier before insertion.

The implemented logical value types are `u64`, `str`, `String`, `[u8; N]`, and any rkyv type that opts in through `RkyvLogicalValue` and passes the alignment gate, with `ScheduledJob` as the worked example.

Keys, ordering, and `redb::Key::compare` are out of scope for this document.

## Goals

- Centralize the redb `Value` implementation in a single wrapper.
- Avoid per-rkyv-type `redb::Value` boilerplate.
- Make redb see only bytes at the storage boundary.
- Keep read views guard-bound and allocation-free where possible.
- Admit rkyv zero-copy reads only for archived graphs proven byte-aligned at compile time, so a read cannot fail because of where redb placed the bytes.
- Return fallible errors from logical decoding and owned conversion, with panicking convenience variants for call sites that prefer to panic.
- Use stable, user-defined type names that are not tied to Rust module paths.
- Allow a native owned/borrowed pair to share one table-compatible encoding; the implemented example is `String`/`str`, which both use the `utf8` format.
- Preserve enough metadata, especially fixed-width information, for redb table layout decisions.

## Non-goals

- Key support and logical key ordering.
- `Option<T>` logical value support.
- True write-side zero-copy.
- `MutInPlaceValue` and reserve-style inserts.
- In-place mutation of existing rkyv values.
- Compatibility with redb's native internal type names.
- Automatic logical-value support for arbitrary `rkyv::Archive` types. Rkyv types opt in explicitly through `RkyvLogicalValue` and must pass the alignment gate; there is no implicit support for every archivable type.
- Direct zero-copy reads for archived graphs that require alignment greater than one. Such values must be copied into an aligned buffer instead.
- Value size and paging policy. Redb has large hard limits; any smaller policy threshold for paged or streamable records lives in a separate layer.

## Architecture

The layer is built from three pieces, each owning one responsibility.

`LogicalValue` is the semantic contract: it defines how a logical type encodes, decodes, views, and owns its bytes. `LogicalValueBytes<V>` is the redb contract: the single `redb::Value` implementation, whose storage representation is raw bytes. `LogicalAccess` is the guard-bound read wrapper that turns a redb access guard back into logical views and owned values. Splitting these keeps the storage boundary narrow — only `LogicalValueBytes<V>` touches redb's value trait — while the logical API stays centered on `V`.

## The `LogicalValue` contract

`LogicalValue` carries a stable `TYPE_NAME` and three associated types that separate the three logical roles. `Owned` is the fully owned, `'static` result of materializing a value. `View<'a>` is the allocation-free read result. `Bytes<'a>` is the carrier produced for writing, constrained so redb can consume it as a slice. A `fixed_width` hook reports a constant byte length when one exists, so redb can make table layout decisions.

Each fallible operation — producing bytes, building a view, and converting a view to owned — has a panicking companion that unwraps and reports the failure with the caller's location. The fallible forms return `ValueSerdeError`; the panicking forms are intended for code paths where a decode failure is a programming error rather than a recoverable condition. `type_name` has a default that wraps the logical slug and can be overridden by parameterized types.

The reason the contract lives in `V` rather than in redb is ownership of the format: the type that defines the bytes also defines how to read them back, instead of inheriting redb's per-type choices.

## `LogicalTypeName`: the stable storage slug

`TYPE_NAME` is a persistent storage-format identity, modeled as a validating newtype around a `&'static str` rather than a bare string. Its constructor validates the slug at compile time: the value must be non-empty and may contain only lowercase ASCII letters, digits, and `-`. Anything else is a compile-time panic. The accepted syntax is intentionally small, for example `u64`, `utf8`, `bytes-fixed`, or `scheduled-job`.

This name describes the stored bytes, not the Rust source path. It should not mirror module paths, struct names, crate names, or version strings. Renaming a module, moving a type, or reorganizing a crate does not force a database migration; the name changes only when the byte format becomes incompatible. Table identity, schema versioning, migrations, and broader namespace policy belong to the table layer. This type only identifies the logical key/value format family, and parameterized logical values may still fold their parameters into the final `redb::TypeName`.

## Error model

Logical serialization and deserialization use a single error type, `ValueSerdeError`. It records the logical phase that failed — one of `bytes`, `view`, or `to_owned` — together with a diagnostic type name and a message, and its display form reads as the phase, the type, and the message. The diagnostic type name is taken from the stable slug rather than the full parameterized `type_name()`, so a parameterized type such as `[u8; N]` reports `bytes-fixed` in errors rather than `bytes-fixed-N`.

The redb `Value` boundary stays infallible, because redb's byte conversions cannot return a `Result`. All fallible work therefore happens above redb. The panicking trait variants bypass `ValueSerdeError` entirely and panic directly with the caller's location.

## `LogicalValueBytes<V>`: the only `redb::Value` implementation

`LogicalValueBytes<V>` implements `redb::Value` for every `V: LogicalValue + ?Sized`. It satisfies the useful part of redb's value contract because its byte conversions are identity operations over the same bytes: redb stores the bytes that `LogicalValue` provides and later returns those same bytes through the access guard. Its fixed-width and type-name reporting both delegate to `V`.

The wrapper is doc-hidden because users do not interact with it directly. It exists so the storage API can open redb tables with a type-specific redb value while keeping the logical API centered on `V`. It is a zero-sized marker and carries a manual `Debug` implementation, so `V` does not need to implement `Debug` merely because redb requires it.

The wrapper deliberately uses `&[u8]` as its redb value type, even though redb's trait comment describes that type as the value with lifetimes substituted. `LogicalValueBytes<V>` is a marker, not a value-carrying type, so the operational contract is that redb's insert and access representation is raw bytes and that reading back the bytes that were written yields the same bytes. This invariant is protected with integration tests. If a future redb release depends on the stricter shape, the fallback is a lifetime-bearing byte wrapper, which adds complexity without changing the public logical API.

Type-name reporting delegates to `V::type_name()` rather than reconstructing a name from the slug, so parameterized types keep their distinct identities.

## Why a byte-only redb boundary

Mapping logical types onto redb-native value implementations where possible, with a special rkyv representation for archived types, would split the design and cause several problems. Rkyv types would need repeated `redb::Value` boilerplate. Native and archived values would have different representation rules. The logical layer would inherit redb's choices, such as redb's native `String` allocating on read while `&str` does not. Type identity would be partly inherited from redb native internal names and partly supplied by the logical layer.

A byte-only boundary gives RedbDber one format contract for native values, byte buffers, fixed arrays, and rkyv-backed values.

## Type names and compatibility

Because `LogicalValueBytes<V>` builds its identity through redb's user-defined type-name constructor, all type names are user-defined names. Even if bytes match redb's native encoding, a table using `LogicalValueBytes<u64>` is not table-compatible with a table opened as redb's native `u64` value type. This is intentional: RedbDber owns the format contract.

Generic logical values can override their type name. The fixed byte array implementation does this so `[u8; 16]` and `[u8; 32]` are different table value types, by appending the length to the `bytes-fixed` slug. Names that look like Rust paths should be avoided unless the path is intentionally part of the storage contract.

## Implemented logical value types

`u64` is stored as a little-endian scalar; its view is a copied `u64` rather than a reference, and it reports a fixed width of eight bytes. `str` and `String` both use the `utf8` format, view as `&str`, and own as `String`; this is the deliberate borrowed/owned pair that shares one stored format and one type name. `[u8; N]` uses the `bytes-fixed` slug, reports a fixed width of `N`, views as `&[u8; N]`, and overrides its type name to distinguish each length. Rkyv types view as `&Archived<T>`, own as `T`, and are admitted through the `RkyvLogicalValue` opt-in together with the alignment gate described below.

## Views

A view is the allocation-free logical read result. It is not required to be a reference.

Scalar views are copied values, because there is no sound borrowed scalar reference into arbitrary redb bytes — `u64` bytes must be decoded from little-endian form, so returning a `u64` directly is honest and avoids a read-state cache whose only purpose would be to lend a reference to a copied scalar. Borrowed string and byte views are true borrows into the guard-held redb value bytes. Rkyv views are also true borrows into those bytes, after validation.

## `LogicalAccess`

`LogicalAccess` wraps a redb access guard for `LogicalValueBytes<V>` and exposes logical reads: a fallible view and a fallible owned conversion, each with a panicking companion. The guard owns the lifetime of the underlying bytes, so any borrowed view it returns is tied to the wrapper and cannot outlive it. For scalar values the view is a copied scalar; for borrowed values it is a reference into the guard's bytes; for rkyv values it is a borrowed archived root.

## Reads

Reads are zero-copy for views that borrow directly from the stored bytes: `&str`, fixed byte-array references, and rkyv archived views. Scalar reads are allocation-free but not zero-copy in the strict reference sense, because they decode to copied scalar values.

For rkyv values the read performs a fallible validation step and returns a borrowed archived root on success. Invalid archived bytes return a `ValueSerdeError` rather than panicking.

## Writes

The write path produces a byte carrier rather than a borrowed slice, because some values already own borrowable bytes and others must produce temporary bytes. For `str` and `String` the carrier borrows the existing UTF-8 bytes; for `u64` it is a small fixed array; for `[u8; N]` it borrows the array; for rkyv values it is a freshly serialized aligned buffer. The carrier must remain alive until the redb insert call has consumed the slice.

This is not write-side zero-copy. Even when the carrier borrows existing bytes, redb copies those bytes into database storage. For rkyv values, serialization also produces a separate archive buffer before redb copies that buffer into the page.

## Why write-side zero-copy is not implemented

Redb 4.1.0 does not expose a raw uninitialized page reservation. A reserve-based path would allocate a placeholder buffer, initialize it, insert that placeholder through redb's normal mutation path, and then expose mutable bytes. That does not remove the page copy, and it requires knowing the exact serialized length up front.

For rkyv, the exact serialized length is data-dependent and normally known only after serialization. A reserve-based path would need a measuring pre-pass or an envelope format. The measuring pre-pass doubles traversal work. The envelope format would make the on-disk value no longer be exactly the rkyv buffer and would complicate reads, because rkyv roots are positioned relative to the end of the slice handed to the reader.

The write policy is therefore ordinary serialize-then-insert, with no advertised write-side zero-copy. This is revisited only if a future redb API exposes true raw reservation, or if a specific large-value peak-memory problem justifies a more complex path. Public-facing API notes state the distinction plainly: reads may be zero-copy; writes are not.

## Rkyv support

Rkyv-backed values use the same `LogicalValue` contract as native values, through an opt-in marker plus a single blanket implementation. A type becomes storable by implementing `RkyvLogicalValue` and supplying a `TYPE_NAME`. A blanket `LogicalValue` implementation then covers every such type that also satisfies rkyv's serialization, portability, validation, and deserialization bounds and passes the byte-aligned archived-graph proof described in the next section: its view is a borrowed `&Archived<T>`, its write carrier is an aligned buffer, and its three operations are rkyv serialization, safe rkyv access, and rkyv deserialization. `ScheduledJob`, with the slug `scheduled-job`, is the worked example.

The blanket implementation is gated on `RkyvLogicalValue` and on the alignment proof, so it is opt-in and verified rather than automatic for every `rkyv::Archive` type. A macro could later generate the `RkyvLogicalValue` declaration for user types, but it would generate only logical-layer code and would force the alignment proof; it would not generate a per-type `redb::Value` implementation.

Rkyv's version, selected features, and archived type layout are part of the persistent byte-format contract. The contract assumes rkyv's little-endian, 32-bit pointer width, and unaligned configuration. Changing any encoding-relevant rkyv setting, or changing archived layout incompatibly, requires a migration or a new type name.

## Rkyv alignment: the compile-time admission gate

Direct zero-copy rkyv reads have one type-level placement requirement: the archived graph must be safe to view from byte-aligned storage. Redb returns the exact stored bytes, but it does not provide a per-value alignment contract for the address of the returned slice. This is harmless for byte views, for UTF-8 views after validation, and for copied scalar views. It matters for rkyv because reading an archived value returns real typed references into those bytes, such as `&Archived<T>`, and those references must be correctly aligned for the archived types they reference.

This is not a memory-safety hole. The read uses safe rkyv access, so validation inspects the actual redb byte slice at runtime and returns an error if the archive cannot be viewed from that address, rather than risking unsound access. The goal of the admission gate is stronger than memory safety: a value accepted onto RedbDber's direct redb-backed rkyv path must not fail intermittently merely because redb placed the same bytes at a different byte offset. A value that validates in one location and fails in another is unacceptable on the direct path, and ruling that out is the reason this gate exists.

The resolution is to make alignment irrelevant for direct redb-backed rkyv values by requiring that every archived object reachable from the archived root has alignment one. An archived graph whose every node is byte-aligned can be viewed from any byte address, so redb's placement can never change whether a read succeeds.

The unaligned rkyv configuration is necessary but not sufficient. It makes rkyv's primitive archived representations suitable for byte-aligned access, but it is not by itself a whole-graph proof. A root archived type can have alignment one while reachable out-of-line data requires stronger alignment — for example, an archived vector header may be byte-aligned while its element storage lives elsewhere in the archive and must satisfy the archived element type's alignment. A root-only alignment assertion is therefore useful but incomplete: it proves only that the archived root can start at any byte address, not that the same holds for archived fields, vector elements, boxed targets, map keys and values, shared-pointer targets, wrapper outputs, or manual archived representations.

General rkyv logical values are therefore admitted through a compile-time validator built on an unsafe marker trait, `RedbByteAlignedArchive`. The invariant of an unsafe implementation of this trait is that the type and every archived object reachable from it have alignment one. The proof is a constant carried by the trait, and the rkyv logical-value path forces that constant to evaluate when it generates the implementation, so a type that cannot satisfy the invariant fails to compile rather than failing at runtime.

For ordinary structs and enums, the generated proof asserts that the archived root has alignment one and then recurses. It descends through every archived field and enum variant payload, and through out-of-line container contents such as vector elements, boxed targets, map keys and values, and shared-pointer targets where those containers are supported. It rejects any field whose archived representation does not itself implement `RedbByteAlignedArchive`. It rejects an alignment attribute greater than one on the archived representation. And it rejects unknown wrapper or archived-as representations unless an explicit, audited wrapper proof is supplied.

Library-provided marker implementations cover only audited archived primitives and containers. A container implementation is valid only when its archived header is alignment one and its archived element type also satisfies the marker — an archived vector, for instance, qualifies only if both its header and its elements are byte-aligned. Manual implementations of the marker are permitted only as an explicit unsafe audit boundary, reserved for manual archive implementations, rkyv wrappers, or third-party archived containers that the derive cannot inspect.

The policy follows directly. The direct path supports rkyv zero-copy reads only for types that pass this compile-time validator. A type whose archived graph requires stronger alignment than the byte store provides must use a different storage strategy, such as a copy into an aligned buffer before access. Safe rkyv access remains mandatory even after the proof succeeds: the proof removes redb placement as a source of read failures, but runtime validation still checks the actual stored bytes for corruption, schema drift, truncation, invalid pointers, and other byte-level invalidity.

## Compatibility with redb native values

Redb's native value implementations make different choices from RedbDber's logical layer. For example, redb's native `String` value reads into an owned `String`, while redb's native `&str` reads as `&str`. RedbDber avoids that distinction by using its own byte wrapper and making `String` share the `str` UTF-8 format.

The consequence is that RedbDber tables should be opened through RedbDber's storage API, not directly as redb-native tables. RedbDber type names are user-defined and distinct from redb internal names.

## Insert API implications

The storage API inserts logical values by first obtaining a byte carrier and keeping it alive across the redb insert. Insert compatibility is not defined solely as identical bytes or identical type names. Semantic wrappers and newtypes may share a physical encoding while still needing explicit compatibility rules at the storage API layer. For borrowed/owned pairs that are intentionally compatible, such as `str`/`String`, the shared type name is deliberate.

## redb API incompatibilities

`LogicalValueBytes<V>` is compatible with redb's storage engine at the byte boundary. It is not a drop-in logical value type for every redb API, because redb sees its value type as raw bytes.

The ordinary table write APIs must be wrapped. Redb's insert paths expect a borrowed value of redb's value type, which is raw bytes for `LogicalValueBytes<V>`. They do not invoke the logical encoding and cannot accept a logical `V` directly.

The ordinary table read APIs must also be wrapped. Redb's lookup, range, iteration, and removal paths return access guards, and reading a guard for `LogicalValueBytes<V>` yields raw bytes. They do not invoke the logical view or owned conversion.

Predicate APIs must not be exposed as logical predicates without a RedbDber adapter. Redb's retain and extract predicates pass the raw key and value bytes to the predicate, so a logical decoding error has nowhere to go unless RedbDber handles it before calling the user predicate.

Reserve-style inserts are not available, because `LogicalValueBytes<V>` does not implement redb's in-place value trait. A byte-level implementation could be added later, but it would still expose raw mutable bytes and would inherit the exact-length and placeholder-insert constraints described above.

Read-only table handles and untyped table handles are raw redb access paths. They are useful for diagnostics, migration, or recovery code, but they bypass RedbDber's logical validation and are not part of the normal logical-value API.

`LogicalValueBytes<V>` is not viable as a `redb::Key` by itself; it does not implement `redb::Key`, and a blanket implementation would be wrong. Redb uses key comparison for leaf lookup, branch traversal, range-bound checks, insertion replacement, removal, and multimap value collections. A raw byte comparator is correct only for encodings whose bytes are canonical and order-preserving for the logical key order. That rules out this value wrapper as a general key wrapper: little-endian scalar bytes are not numeric order-preserving, rkyv archived bytes are not generally logical order-preserving, and fallible rkyv validation cannot be reported from a comparator. Keys need a separate key contract with an explicit total comparator and a policy for corrupt bytes.

Multimap tables carry this restriction twice, because they require both key and value to be redb keys: each key's values are stored in sorted inline leaves or subtrees. `LogicalValueBytes<V>` is therefore not a valid multimap value type unless that logical value has a real key comparator.

Finally, `LogicalValueBytes<V>` must not be composed through redb's native composite value and key implementations, such as those for vectors, arrays, and tuples. Those implementations call the element's byte conversions and sometimes its comparator. With `LogicalValueBytes<V>` the element is raw bytes rather than a logical value, so the composed redb type would not perform RedbDber decoding, validation, or logical ordering.