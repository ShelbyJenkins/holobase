# RedbDber typed field selectors

## Status

This document records settled constraints and their Rust-level consequences. It
does **not** choose map declaration, enrollment, query, selector syntax, or
selector representation. Existing prototypes are not authoritative.

### Fixed requirements

- Selectors are tied to and discoverable from the record type.
- Consumers declare no public marker ZSTs.
- A map has one obvious declaration.
- Index enrollment is local and easy to edit.
- Construction and declaration validation occur during const evaluation.
- A map has no separate identity type.

### Preferences, not requirements

- Avoid call-site macros.
- Keep concrete selector implementation types private.

## Interpretation

**Selectors are record-led.** Users begin with the record type rather than
separately discovering names such as `HumanEmail`, `HumanFields`, or a marker
module. A selector must identify both the record and the exact field, including
same-typed sibling fields. The final spelling remains open.

**Consumers declare no public marker ZSTs.** Users must not create or maintain
public zero-sized types solely to identify fields, maps, or indexes. Generated
private implementation types are allowed. Generated public support is acceptable
only when required by the selected surface.

**A map has one declaration.** The map and its enrolled indexes have one
authoritative user-maintained declaration. Generated support may be derived from
it, but users must not synchronize a map value, an identity type, and separate
trait implementations.

**Enrollment is local.** Adding, removing, or changing an index is a small edit
at that single declaration site. Per-field declarations scattered through a
module do not satisfy this requirement.

**Construction is const.** The declaration and its validation must run during
const evaluation so invalid configurations fail at compile time. This applies to
declaration construction, not to runtime database operations.

**There is no map identity type.** The design must not introduce `Humans`,
`__Humans`, `HumanIndexes`, or a const-generic token whose purpose is to give one
map a distinct Rust type for trait resolution. Ordinary persistent identity data,
such as a name or version, is not prohibited.

## Preference tradeoffs

**Avoid call-site macros.** An associated surface is preferred because it
supports ordinary `Human::` completion. A macro remains an option if it creates
a materially better API or visibility boundary. It would still need metadata or
support generated with the record; a macro cannot inspect arbitrary type fields
through Rust's type system at its invocation site.

**Keep selector types private.** Ideally, callers use a public selector contract
while each field's concrete generated type remains unnameable. A callable
associated item may return an opaque type. A public associated field or constant
generally needs a reachable concrete type, so that spelling works against this
preference.

## Rust constraints affecting implementation

- Traits are implemented for types, not individual const values. Two constants
  of the same map type cannot receive different trait implementations.
- With no separate map identity type, per-map index configuration cannot live
  solely in trait implementations selected by the map's Rust type.
- The single declaration must therefore contain, produce, or generate its index
  configuration in a const-compatible form. This does not select a builder,
  attribute, item macro, or internal representation.
- Const evaluation cannot construct an ordinary heap-backed growable registry.
  Candidate representations include bounded arrays, type-level structures, and
  generated static data.
- Same-typed sibling fields require distinct identities. Possible mechanisms
  include private nominal types or internal compile-time metadata.
- Declaration invariants must be const-checkable. Likely examples include
  duplicate enrollment, a selector for the wrong record, invalid policy values,
  or capacity overflow if a bounded representation is chosen.

## Open selector surfaces

These examples concern selector spelling only and imply no map API.

| Candidate | Main consequence |
|---|---|
| `Human::FIELDS.email()` | Strong type-led discovery; can potentially return an opaque private selector; may require a reachable namespace behind `FIELDS`. |
| `Human::FIELDS.email` | Compact and discoverable; generally exposes the descriptor's concrete type. |
| `Human::fields().email()` | Can return an opaque selector; uses a function instead of an associated constant and still needs an intermediate namespace design. |
| `field_of!(Human, email)` | Explicitly names the record but gives weaker `Human::` completion and macro diagnostics. Whether this is sufficiently discoverable remains open. |

## Open map declaration design

No concrete map or enrollment syntax is selected. Candidate families may include
an ordinary const expression, an attribute or item macro, or another single-item
const-capable declaration.

Every candidate must provide one user-maintained declaration, local enrollment,
no consumer-declared public marker ZST, no separate map identity type, and const
construction with compile-time validation.

A user-written map constant plus a separate trait implementation is not assumed:
the trait cannot target the constant itself, and distinguishing the map through
trait resolution would require another type-level identity or synchronization
mechanism.

## Non-decisions

This document does not decide:

- map declaration, enrollment, or query syntax;
- selector method, value, function, or macro spelling;
- marker-centric versus descriptor-centric selectors;
- public versus private concrete selector types;
- cardinality, versioning, sparse behavior, or key conversion;
- selector metadata or projection requirements;
- catalog representation or capacity;
- how any prototype or deleted module would implement the design.

It makes no claim about existing schema, archive, table, codec, or storage code.