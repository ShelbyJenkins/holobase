# RedbDber open design notes

The main `README.md` contains the accepted design. This document contains unresolved
design decisions, research questions, and conflict history so tentative material does
not read as part of the contract.

## Design decisions


### Table registration and validation timing

The accepted design keeps an internal catalog as the logical authority and validates
a table declaration when that table is first accessed.

Decide whether applications should optionally register every table declaration when
opening `Db` so all table schemas, key strategies, and comparator identities can be
checked eagerly.

### Public multimap support

Managed indexes may use private multimap tables. Decide whether multimap operations
should ever become a public feature independently of indexes or remain permanently
internal.

## Research questions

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

