# RedbDber logical value design

## Summary

The logical value layer treats the storage engine as a byte store. Values enter and leave the engine through a private raw-byte wrapper, while the logical layer handles encoding, decoding, views, owned results, and fixed-width metadata.

Declared identifiers carry the schema meaning that the engine checks at open. Each logical value reports an identifier derived from its storage identity; a logical key also includes the table’s order identity.

Reads are zero-copy when the view can borrow directly from stored bytes, such as string views, fixed byte-array views, and archived views. Scalar reads are allocation-free but not reference-based, because the scalar must be decoded from its stored form.

Writes are never zero-copy because the engine copies inserted bytes into its own pages.

Key ordering is a table-level decision. This document covers the value contract, the byte boundary, and the read and write model shared by all logical values.

## The byte-only storage boundary

The byte-only boundary gives every logical value the same engine-facing representation: raw bytes. Native values, byte buffers, fixed arrays, and archived values all cross the storage boundary through the same wrapper.

Using the engine’s native value implementations was rejected because it would split the design by value family. Serialized values would need per-type engine boilerplate, native and encoded values would follow different representation rules, and identity would come partly from engine names and partly from RedbDber identifiers.

Keeping the engine boundary byte-only leaves format ownership with the logical layer. The engine stores, indexes, and returns bytes; RedbDber defines what those bytes mean.

## The logical value contract

The logical value contract belongs to the logical type. It defines how the type produces bytes, builds an allocation-free view, materializes an owned value, and reports a fixed width when one exists.

The engine boundary is a single raw-byte implementation of the engine’s value contract. Only this boundary touches the engine’s value trait, so the rest of the logical API stays centered on the logical type.

For keys, the same boundary is parameterized by the table’s order identity. Ordering is supplied by the table and does not change the value’s byte representation.

The guard-bound read wrapper turns an engine access guard into logical views and owned values. Borrowed views remain tied to the guard’s lifetime.

Each fallible operation has a panicking companion. The fallible forms support recoverable encode or decode failures; the panicking forms support call sites where such failures are programming errors and should report the caller’s location.

Keeping these responsibilities separate leaves format ownership with the logical type and isolates engine-specific behavior at the byte boundary.

## Shared borrowed and owned formats

One stored format may serve both an owned type and its borrowed counterpart.

The implemented example is the string pair: `String` and `str` both use UTF-8 bytes, both read as a borrowed string slice, and both materialize as `String`.

The shared storage identity is intentional. It makes the pair table-compatible because they declare the same physical format, not because their bytes happen to match.

## Reads

Reads are zero-copy when the view can borrow directly from the stored bytes, such as string views, fixed byte-array references, and archived views. These borrowed views are tied to the engine guard and cannot outlive it.

Scalar reads are allocation-free but not reference-based. A scalar must be decoded from its stored byte form, so its view is the decoded value itself.

Archived reads validate the stored bytes before returning a borrowed archived root. Invalid bytes produce a recoverable error.

## Writes

Writes produce a byte carrier rather than a borrowed slice. The carrier may borrow existing bytes, such as string bytes or a fixed byte array, or own temporary bytes, such as a scalar’s fixed byte array or an archived value’s serialized buffer.

The carrier must stay alive until the engine insert consumes its slice.

Writes are not zero-copy. Even when the carrier borrows existing bytes, the engine copies those bytes into its own pages. Archived writes also serialize into a separate aligned buffer before that copy.

Write-side zero-copy is not implemented because the engine does not expose true raw page reservation for this path. A reserve-based design would need the exact serialized length up front; for archived values, that length is data-dependent and normally known only after serialization.

Measuring first would double traversal work. Using an envelope would change the stored bytes and complicate reads. The write policy is therefore serialize-then-insert, unless a future engine API or large-value memory issue justifies a more complex path.

## Value families

Two value families share the same logical value contract: native values and encoded values.

The **native** family covers types that are their own persistent byte format: numeric scalars, booleans, characters, the unit type, strings, byte buffers, fixed byte arrays, and single-field newtypes over native values.

Native values need no separate serializer. A native newtype delegates its byte format to the wrapped type while still reporting a newtype-marked storage identity making them incompatible with raw native values or other newtype wrappers with the same inner values.

The **encoded** family covers payloads that must be serialized through a selected codec. Callers insert and read the bare payload; the storage declaration chooses the codec.

Archived values can read as borrowed archived roots after validation. JSON values read by decoding into owned values rather than borrowed views.

## Engine boundary compatibility

The raw-byte wrapper is compatible with the engine at the storage boundary, but it is not a drop-in replacement for the engine’s native value types. The engine sees the wrapper as raw bytes, not as a logical value.

RedbDber tables should be opened through RedbDber’s storage API rather than directly as native engine tables. RedbDber’s declared identifiers are project-defined identity strings, distinct from the engine’s internal type names.

The engine’s native value implementations may make different choices from this layer. For example, the engine can distinguish an owned string from a borrowed string slice, while RedbDber gives both the same UTF-8 storage format when they are intended to be table-compatible.

Ordinary reads and writes must be wrapped. Engine insert APIs accept raw bytes and do not perform logical encoding. Engine lookup, range, iteration, and removal APIs return guards over raw bytes and do not perform logical view or owned conversion.

Predicate-style APIs need an adapter before they can be exposed as logical predicates. The engine gives predicates raw bytes, so the logical layer must decode and handle any error before calling user code.

Reserve-style inserts are not part of the normal logical-value API. A byte-level reserve path could be added later, but it would expose raw mutable bytes and inherit the exact-length and placeholder-insert constraints of that style of API.

Read-only and untyped table handles are raw access paths. They may be useful for diagnostics, migration, or recovery, but they bypass logical validation and are not part of normal logical-value access.

The raw-byte wrapper is not an engine key by itself. It becomes usable as a key only when a table attaches an order, because ordering is a table-level decision.

The wrapper are not composed through the engine’s native composite implementations for vectors, arrays, or tuples. Those implementations would operate on raw bytes instead of logical values, so they would skip logical decoding, validation, and ordering.


## Outstanding questions

### Design decisions to make

- **Optional-value support.** Whether the layer should offer a first-class
  optional logical value, and if so whether it is a native construct or an encoded
  one, is undecided. Today an absent value is expressed by the table operation's
  not-found outcome rather than by an optional value type.

### Research questions to resolve

- **The stability of the byte-only boundary across engine versions.** The wrapper
  relies on the operational contract that the engine's insert-and-access
  representation is raw bytes and that reading back written bytes yields the same
  bytes. Confirm this holds across the engine versions RedbDber intends to accept,
  and characterize the fallback if a future engine release depends on a stricter
  value shape.

- **Engine value-size and transaction-size limits.** Measure or
  document the engine's current limits so the boundary between storing a value as
  one record and paging it into a separate layer can be set on evidence rather
  than assumption.