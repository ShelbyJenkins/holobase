# RedbDber open design notes

The main `README.md` contains the accepted design. This document contains unresolved
design decisions, research questions, and conflict history so tentative material does
not read as part of the contract.

## Design decisions

### Unchecked archived access

The accepted baseline validates rkyv bytes before structured-key comparison and uses
a deterministic fallback when preparation fails.

A future implementation may use `rkyv::access_unchecked` only if it can establish a
sound invariant for every byte slice redb may pass to the comparator. Decide whether
such a mode should exist at all, and what evidence is sufficient to make persisted
bytes trusted despite corruption, replacement, or incompatible files.

### Native key allowlist

Choose the first automatic `NativeKey` set. Candidates include fixed-width signed and
unsigned integers, `bool`, `char`, `String`, fixed byte arrays, and UUID. Keep floats,
platform-sized integers, and arbitrary composite types out unless their total order
and stable representation are explicitly defined.

### Public key trait shape

Choose the final names and exact generic shape of the two user-facing key contracts.
Generic CRUD code needs an internal umbrella that accepts either native or archived
keys without exposing redb or pretending Rust supports an `A or B` trait bound.

Decide whether the umbrella is sealed and whether the archived comparator is selected
by an associated comparator type, a default method, or another generic parameter.

### Comparator identity

Define how a user-supplied archived comparator declares a stable identity and version.
The identity must be available to the table catalog and private redb type name without
using Rust type names.

Decide whether comparator identities are free-form strings, numeric values scoped to
a table, or a structured pair containing algorithm and version.

### Comparison diagnostics

Choose the diagnostic mechanism used when structured-key preparation fails inside
`redb::Key::compare`. The callback can execute many times for one operation, so the
mechanism needs deduplication or rate limiting and must not affect comparison results.

Define how callers learn that a comparison fallback occurred when ordinary error
propagation is unavailable.

### Table registration and validation timing

The accepted design keeps an internal catalog as the logical authority and validates
a table declaration when that table is first accessed.

Decide whether applications should optionally register every table declaration when
opening `Db` so all table schemas, key strategies, and comparator identities can be
checked eagerly.

### Read-result metadata

Define concrete metadata and its mutation rules before adding it to the persistent
record envelope. Candidates such as creation time, last-update time, and revision
number have different transaction and migration implications.

Until this is resolved, the result wrapper contains the logical key and decoded value
only.

### Public error granularity

The accepted baseline uses project-owned contextual errors containing operation,
table, stage, compatibility details, and a source or diagnostic message.

Decide whether individual operations eventually need narrower error enums in addition
to that shared representation.

### Public multimap support

Managed indexes may use private multimap tables. Decide whether multimap operations
should ever become a public feature independently of indexes or remain permanently
internal.

## Research questions

### Rkyv access from redb byte slices

Confirm the selected unaligned rkyv format works for every slice shape and lifetime
returned through the private redb value wrapper. Document the exact safety and
validation assumptions at the boundary.

### Structured-key comparison cost

Benchmark direct archived comparison, checked archived comparison, and
`DeserializeThenOrd` with representative small, large, and composite keys. Measure
validation cost, allocation, B-tree comparison count, and the effect on point lookup
and insertion.

### Fallback total-order audit

Prove and test that operand preparation, fixed success/failure class ordering, and
bytewise ordering among failed operands satisfy antisymmetry, transitivity, and totality
for every byte string.

Also verify that a user comparator cannot violate these properties without an early,
repeatable diagnostic during development.

### Comparator equality and redb behavior

Confirm every redb operation relied on by RedbDber treats comparator `Equal` as key
identity even when the two encoded byte sequences differ. Determine whether any
maintenance, compaction, or verification path assumes byte equality instead.

### Rkyv compatibility corpus

Define golden archived values and keys that gate dependency upgrades and format
changes. Confirm which rkyv patch and minor releases are byte-compatible under the
selected explicit format-control features.

### Redb compatibility checks

Verify the guarantees around persisted redb type names, table opening, and file-format
compatibility across the redb versions RedbDber intends to accept.

### Storage limits

Measure or document current redb key-size, value-size, and transaction-size behavior
for the larger project. Determine when values must be paged instead of stored as one
record.

