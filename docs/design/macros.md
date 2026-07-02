# RedbDber Derive Design

## Summary

RedbDber offers a single attribute that a type wears to declare how it may be
stored. The attribute takes, for each role a type plays — value, key, or both —
the storage category to use for that role. From that declaration it makes the
type storable: it arranges for the type to be serialized when required, and it
registers the type on the storage path it named.

This document explains why the surface is one attribute rather than several, why
the storage category is required rather than defaulted, how the roles a type
plays are reconciled, and where the boundary between the attribute and the
runtime library falls. It does not restate the placement guarantees of the
archived path, which are the subject of `rkyv.md`, nor the value and key
contracts themselves, which are the subject of `value.md` and `key.md`, nor the
table contract that selects among a type's declared capabilities, which is the
subject of `table.md`.

## Two forces pin the shape

The whole design of the attribute is determined by two requirements from the way
the storage paths work.

The first is that the compact native path must be **discoverable**. There is a
compact way to store a scalar newtype as a key, storing its bytes directly, and a
general encoded way that serializes. If a type could declare a role without
naming a category — if declaring a value silently meant "serialize it" — nobody
would find the compact native option, because it would be hidden behind a default
they never had reason to override. So the category is required. Every first use of
the attribute must state whether a role is stored natively or encoded, which
forces the native option to surface. The encoded common case is kept short in a
different way: the encoded category may be written without naming a format and
defaults to the primary encoded format, so choosing "encoded" does not force a
choice between formats, only the visible choice between native and encoded.

The second is that a type used as both a value and a key must **deduplicate**, not
error. Being both a value and a key on the same encoding is common and sensible,
but the machinery each role emits overlaps: emitting the serializer setup, or the
membership declaration for the archived path, twice for one type is a hard
duplicate-definition error. So exactly one emission must happen when a type plays
both roles on one encoding. That "emit once" is only reliable when both roles are
seen together and folded before anything is emitted. Two independent attribute
macros could not do this: neither can reliably see, strip, and merge the other's
declaration. This is the reason the surface is a single attribute — all roles land
in one declaration, and reconciling them is a single fold over that declaration.

## The role-and-category model

A declaration is a set of role-and-category pairs. The roles are value and key.
The categories are native, or encoded with an optional format. Native means the
type is its own byte format. Encoded means the type is serialized by a named
format, defaulting to the primary one; other formats are feature-gated and known
to the parser but rejected with a targeted error unless their feature is enabled.

The declaration is normalized to at most one entry per storage kind. Because the one
thing that used to differ between the value and key roles — key ordering — is now
chosen by the table (see `table.md`) rather than emitted by the macro, the two roles
produce the same storage admission for a given encoding, and normalizing them
together collapses them to a single emission rather than a conflict. The role a type
declares records its intended use, but it no longer changes what is emitted; it is
the table, not the macro, that turns a value into a key by supplying an order. That
the role now drives no differential emission is what makes the vocabulary itself a
candidate for simplification, discussed in the outstanding questions.

A bare attribute with no declaration at all is an error, and a deliberately
informative one. It is the discovery mechanism: the error lists the categories,
so the native option cannot be silently missed the way a defaulted role would
hide it. The required category and the discovery error are two halves of the same
decision — the first makes the choice explicit at every use, and the second makes
the choice legible the first time someone reaches for the attribute without
knowing the options.

## A thin attribute over a library-owned mechanism

The attribute does exactly one thing that ordinary code cannot do: read a struct
or enum and enumerate its field and variant payload types. Everything else — the
membership marker for the archived path, the alignment self-check, the audited
floor of foreign types, the codec bounds, and the delegation used by native
newtypes — lives in the runtime library and is described in `rkyv.md` and
`value.md`. The attribute likewise never emits a key comparator: how a key's bytes
are ordered is a table decision owned by the table definition rather than by the
type (see `table.md`), so it sits deliberately outside the macro.

Keeping the attribute this thin is a deliberate boundary. Syntax inspection is the
one capability that genuinely requires a macro; the rest is normal Rust that is
easier to read, audit, and test than generated tokens. The attribute's job is to
gather the type's shape and hand it to library machinery, not to encode the
storage design itself. The design lives in the library; the attribute only feeds
it the one fact it cannot compute on its own.

## Routing through the crate, and pinning the format

All serializer references the attribute emits go through the crate's own
re-exports rather than naming an external serializer directly. This has two
effects. A downstream user needs no direct dependency on the serializer, because
the generated code reaches it through RedbDber. And the crate pins the
serializer's version and configuration in one place, which matters because the
serialized layout of a stored type is part of the on-disk format. Centralizing the
serializer reference centralizes the compatibility surface: the format contract is
controlled by the crate, not scattered across downstream dependency declarations.

## Fail-closed validation

The attribute rejects, before emitting anything, inputs that would make the
downstream storage guarantees unsound or meaningless. It does so at the attribute
because that is the earliest and clearest place to produce a diagnostic, and
because rejecting bad shapes up front keeps the assumptions the later machinery
depends on valid.

Unions and borrowed payloads are rejected on every path: the storage model is
built for owned, self-contained data, and a payload that borrows has no
well-defined stored form. On the encoded archived path, a payload that is generic
or const-generic is rejected, because the serialized layout of a stored type —
including its alignment — is part of the on-disk format, and a type parameter
would make that layout depend on the instantiation. The requirement is one
concrete stored shape per stored type, so the layout that is admitted is the
layout that is actually stored. This rejects payload-owned parameters only; it does
not reject a concrete type that merely *contains* a generic container, because that
container's instantiation is itself concrete.

The archived path also rejects the serializer's own layout-affecting attributes
and any visible alignment override. These are rejected because the placement proof
for the archived path assumes that a source field type corresponds to its ordinary
serialized form. An attribute that redirects how a field is serialized, or an
alignment override that would change the serialized layout, breaks that assumption
and would let a proof succeed while describing the wrong thing. Forbidding them
keeps the proof honest. The full argument for why these break the proof is in
`rkyv.md`; from the attribute's side, the policy is simply to reject anything that
would make the later self-check describe a layout other than the one being stored.

## Capabilities versus the table's choice

Declaring native and encoded on one type produces independent, coexisting
capabilities. The two do not conflict, because they register the type on distinct
paths, and the native and encoded forms of one type are distinct storable things.
A type that declares both can be stored either way.

Which way it is actually stored is a decision made where a table is defined, not
where the type is declared. The attribute declares *what encodings a type supports*;
the table declares *which one it uses* and, for a key, *how its bytes are ordered*.
This separation is the point. A type can advertise several ways to be stored, and each table that uses
it picks the one appropriate to that table, without the type having to commit to a
single choice for all uses. The table contract itself — its persistent name,
version, and schema — is the subject of `table.md`.

Native newtypes are used directly in a table, because a native newtype's
declaration chains through the native path to the value and key contracts without
a wrapping tag, while encoded types are used through their encoding's tag. This
keeps the compact native case compact at the point of use as well as at the point
of declaration.

## Where key use and ordering are decided

For every category, the value and key roles emit the same storage support, so the
role is informational rather than structural: one declaration serves both. Whether a
type is *actually* usable as a key — and under what order — is not decided by the
attribute at all. It is decided where a table that keys on the type is defined, at
which point the table must supply an order and the requirement either resolves or
does not.

This is fail-closed at the point of use, which is the right place for it: a table
that keys on a value for which no total order is available or supplied produces an
error exactly when it is defined, rather than at the type's declaration where the
intended use and desired order are not yet known. The one caveat is that the error
surfaces at the table definition, not at the attribute, so the design's obligation is
to make that error location predictable rather than surprising. That obligation is
recorded as an open decision in `table.md`.

## Status and future work

Because the role a type declares no longer changes what the attribute emits, the role
is becoming vestigial, and the vocabulary is a candidate for simplification toward
declaring only a storage format — encoded or native — without a role. A
compatibility-preserving path keeps the current spellings: declaring a key on an
encoding still admits that encoding but no longer implies any comparator, declaring a
value on an encoding admits it identically, and declaring a native key still emits
the same native support; the table layer is then what enforces whether a chosen key
specification has an order. Renaming or dropping the role can follow later without
changing the mechanism.

Beyond the primary encoded format, one feature-gated encoded format exists today
(JSON), and additional built-in encoded formats are expected to follow the same
pattern. Adding a format is a repeatable recipe rather than a redesign: introduce
a crate feature and a matching derive feature, gate the runtime dependency and the
runtime codec and the public alias behind the feature, propagate the feature from
the crate to the derive, teach the parser the format name, reject it with a
targeted error when its feature is disabled, and emit only the serializer setup
that format needs. The Cargo shape is:

```toml
[features]
some-format = [
    "dep:some_runtime_dep",
    "redbdber-derive/some-format",
]
```

with a matching feature declared in the derive crate. Documented per format should
be its allocation behavior, its key-ordering behavior, and its compatibility
rules, since a format's serialized bytes and any format-specific serializer
attributes are part of that format's persistent contract.

## Outstanding questions

### Design decisions to make

- **The attribute's name.** Using the crate name as the attribute name requires an
  import or a path-qualified form and reads with a stutter when path-qualified.
  Whether to give the attribute a distinct name to remove the stutter, at the cost
  of a less obvious association with the crate, is an open call. The mechanism is
  identical either way.

- **Whether to drop the role from the vocabulary.** Now that value and key emit the
  same storage support, the role records only intended use. Whether to keep it,
  reduce it to a hint the table layer reads, or drop it in favor of declaring a bare
  storage format is an open decision, and it interacts with the attribute-name
  question above.

- **Friendlier diagnostics for shapes that fail downstream.** Some inputs are not
  rejected by the attribute but fail later as a consequence of the storage model —
  most notably directly self-referential types, which fail as a membership cycle
  when stored (see `rkyv.md`). Whether the attribute should detect and diagnose
  these directly, trading a little inspection for a clearer message, is undecided.

### Research questions to resolve

- **Spelling versus identity in rejection.** Rejections that key on an attribute
  being present are robust, but any future rule that must recognize a *type* by
  name in tokens (rather than by trait resolution) is fragile, because a type has
  many spellings. Establish which validation rules can be expressed structurally
  and which would depend on recognizing spellings, so the latter can be avoided or
  pushed to the runtime library where identity, not spelling, is available.