# RedbDber typed field selectors

## Goal

For some type we annotate the struct like this.

```rust
#[redbdber]
struct Human {
    #[redbdber(unique)] // not required - implied - but here for clarity
    email: String,
    #[redbdber(many)]
    created: u64,
    #[redbdber(many)]
    updated: u64,
}
```

This derives code that allows us to create a map. 

```rust
const HUMANS: Map<u64, Human> = Map::new("humans", 1);
```

And managed indexes some how in a way that is compile time type safe.

Either with trait implementation.

```rust
impl ManagedIndex for HUMANS {
    ....
}
```

or by chaining the initial declaration.

```rust
const HUMANS: Map<u64, Human> = Map::new("humans", 1).with_index(Human::FIELDS::email);
// or
const HUMANS: Map<u64, Human> = Map::new("humans", 1).with_index(Human::FIELDS::email());
// or
const HUMANS: Map<u64, Human> = Map::new("humans", 1).with_index(Human::FIELDS.email());
```

And then to query

```rust
let human_maybe = HUMANS::find(1); // by key
let human_maybe = HUMANS::find_by::(tx, some_way_to_reference_index, email); // turbo fish or function parameter

let humans = HUMANS::find_by::(tx, some_way_to_reference_multimap_index, created) // because it's marked as many it returns multiple
```

An index derives its physical-name prefix from the map's complete physical
identity and carries an independent nonzero version. Reindexing one field does
not change the primary map or its other indexes.

## Purpose

A typed field selector names one direct field of one structural record. The
selector is generated from the record declaration and is used by managed index
declarations and indexed operations through syntax such as:

```rust
Human::FIELDS.email()
```

The descriptor carries enough type information for Rust to reject a selector
from another record and to distinguish same-typed sibling fields. It also keeps
the canonical schema entry and the owned and archived projections together so
callers cannot accidentally synchronize those facts by hand.

A selector describes record structure. It does not decide whether a map indexes
the field, whether the index is unique, which physical version it uses, or
whether an optional value participates sparsely. Those are map-specific index
policies.

## Representation choice

There are two viable representations for the value returned by
`Record::FIELDS.field()`.

### Marker-centric

The accessor returns a unique generated marker type. That marker implements a
`RecordField` trait containing the schema and projection behavior.

This makes selector values zero-sized, keeps behavior statically dispatched,
and stores no function pointers. It requires one behavioral trait
implementation per field and makes the hidden marker responsible for all field
behavior.

### Descriptor-centric

The accessor returns `Field<R, V, M>`, where `M` is a unique generated identity
marker. The reusable descriptor stores the schema reference and owned and
archived projection function pointers.

This requires only one reusable `Field` implementation and no public field
trait. Per-field generation consists of one behavior-free identity marker and
one accessor method. The cost is that each descriptor value contains a schema
reference and function pointers rather than being zero-sized.

The descriptor-centric representation is selected. Reducing per-field
behavioral implementations is worth the small descriptor value, and it keeps
the field's behavior visible as data consumed by `ManagedIndex<K, F>` rather
than hiding that behavior in generated marker implementations.

`Fields<R>` in this comparison is conceptual shorthand for the typed field
namespace. The method-bearing namespace must be a local generated type for each
record because Rust does not allow downstream macro expansion to add inherent
methods to a reusable `Fields<R>` type owned by `redbdber`. This codegen
constraint changes the factory type, not the marker-centric versus
descriptor-centric decision.

## Descriptor identity

Every selector returns the same reusable descriptor family:

```text
Field<Record, Value, Identity>
```

`Record` is the structural root, `Value` is the declared owned field type, and
`Identity` is a generated nominal marker for that exact field.

The record parameter separates equally named fields on different roots. The
identity marker separates same-typed siblings on one root. The marker carries no
behavior; field behavior remains data in the descriptor.

Declaration position is used to find the schema entry but is not the public
field identity. A const-generic declaration index would distinguish fields, but
inserting or reordering an earlier field would then change the selector type of
an otherwise unchanged named field. Nominal markers avoid coupling the public
selector type to declaration order.

There is no public `FieldProjection` trait in the initial API. Consumers can be
generic over `Field<R, V, M>` directly, and the descriptor's operations are
inherent. A trait can be added if a later index API needs abstraction over more
than the generated descriptor family.

## Generated field namespace

The method-bearing field namespace is generated once per record. It cannot be a
single reusable `Fields<R>` type owned by `redbdber`: macro expansion occurs in
the record's crate, and Rust does not permit that crate to add an inherent
`impl` to a foreign type even when a local record appears as a type argument.

A locally generated extension trait could add field methods to a reusable
library-owned `Fields<R>`, but callers would need that trait in scope. Field
discovery would then depend on imports, diagnostics would expose generated
traits, and multiple extension traits could make method resolution ambiguous.
It would also make cross-module visibility depend on trait reachability rather
than only on the source field. The design therefore uses a local inherent-method
namespace instead.

Each record therefore receives a definition-site support module containing a
local `Fields` type and its field identity markers. The module has a reserved,
deterministic name derived from the record identifier. It is public only as far
as the record is public and is hidden from generated documentation.

The support module is the only sibling item generated for field selection. The
surrounding module does not receive companion types or markers such as
`HumanFields`, `HumanEmail`, or `HumanGroupId`. `Fields` and every field identity
remain inside `__redbdber_fields_Human`.

The record exposes one associated `FIELDS` constant of that local `Fields` type.
Selector methods are inherent methods on the local type, preserving
`Record::FIELDS.field()` without requiring a trait import.

The support module copies the record's visibility. For a public record, its
`Fields` type and identity markers are technically public because the associated
constant and selector return types must expose reachable concrete types.
`#[doc(hidden)]` does not make those types private. Every marker is `pub` within
the module, while each selector method copies its source field's visibility. A
collision with the reserved support-module name is a compile-time error.

The intended caller-facing surface is the record, `Record::FIELDS`, and its
selector methods. Direct use of the support-module paths is supported generated
surface but is not the intended invocation style.

Documentation-hidden support paths are still semver-observable when they occur
in a public return type. Module and marker naming is therefore deterministic,
injective, and case-preserving. An unchanged named field retains its marker path
when other fields are inserted or reordered; renaming the record or field
changes that path. These names are supported generated surface, but they are not
application extension points.

## Generated surface

The library defines `Field<R, V, M>` once.

Each structural record generates:

- one documentation-hidden support module;
- one local `Fields` namespace type;
- one associated `FIELDS` constant.

Each direct named field generates:

- one behavior-free identity marker;
- one accessor method on the local `Fields` type.

The descriptor-centric representation does not generate a `RecordField`
implementation or bespoke descriptor type per field. It also needs no
field-name constants, field-specific index types, or runtime field registry.
The per-record namespace contains no field behavior; it exists only to host the
inherent methods required for `Record::FIELDS.field()` on stable Rust.

## Descriptor behavior

A descriptor holds:

- a reference to the exact `SchemaEntry` already present in the record schema;
- a total projection from `&R` to `&V`;
- a total projection from `&Archived<R>` to `&Archived<V>`;
- the zero-sized identity marker in `PhantomData`.

The owned projection follows the ordinary source field. The archived projection
has this shape:

```rust
for<'a> fn(&'a rkyv::Archived<R>) -> &'a rkyv::Archived<V>
```

No fourth archived type parameter is needed. Under the pinned rkyv contract,
`Archived<V>` is exactly `<V as Archive>::Archived`, which is the type emitted
for an ordinary archived field. RedbDber rejects field adapters that could
replace that relationship.

The projection does not return `V::View<'a>`. A standalone `Storable` view and
an embedded archived field are different contracts. For example, the standalone
view of `u64` is a native value while its archived field uses rkyv's endian-aware
representation. Some admitted field types also do not implement `Storable` at
all.

`R` and `V` must be `RkyvAdmitted`. A selector does not require `V: ArchivedOrd`
or `V: Storable`: archived ordering and standalone indexability are requirements
of the operation consuming the selector, not requirements for naming a field.

The general `Storable` contract does not promise that `R::View<'a>` is an
archived structural root. An index consumer starting from that associated view
uses the generated-root equality:

```rust
for<'a> R: Storable<View<'a> = &'a rkyv::Archived<R>>
```

This bound is satisfied by structural roots and keeps the descriptor projection
free of a double reference to `R::View`.

## Schema binding

Generated selector construction passes the field's original declaration index
to the hidden descriptor constructor. The constructor obtains
`<R as RkyvAdmitted>::SCHEMA`, requires its root to be `Schema::Fields`, and
stores a reference to the entry at that index.

This lookup reuses the exact entry embedded in the root schema. It does not
regenerate a field name or child schema and needs no additional public accessor
on `Schema`.

Named schema entries stay in declaration order. Comparison-position helpers
wrap a child in `Schema::Order`; they do not reorder the entries slice. Payload
metadata likewise wraps the child at its declaration position. The lookup index
therefore counts every declared named field regardless of comparison order or
payload status.

The descriptor constructor and selector methods are `const fn`. References
and non-capturing projection function pointers can be stored during const
evaluation. Methods that invoke a stored function pointer are ordinary runtime
functions because Rust does not permit function-pointer calls during const
evaluation.

## Visibility and construction

Every selector method copies the source field's exact visibility. A private,
`pub(super)`, `pub(crate)`, or restricted field receives a method with the same
restriction. `FIELDS` itself does not expose a restricted field because the
corresponding method remains inaccessible.

The descriptor's fields are private. Macro expansion in another crate has no
special access to private runtime items, so its constructor must be reachable
through public, documentation-hidden macro support. This means complete sealing
against deliberate application construction is not available without treating
a logical consistency contract as an unsafe Rust contract.

The constructor is therefore unsealed in the same sense as `Storable`: its
invariants are documented, generated code is the supported caller, and direct
application use is unsupported. A forged descriptor cannot violate memory
safety through the safe function-pointer types, but it can violate persistent
index identity and maintenance correctness.

## Eligible records and fields

Selectors are generated automatically for direct named fields of a structural
struct root declared with `#[redbdber]`.

Selectors are not generated for:

- enums;
- `#[redbdber(admitted)]` nested types;
- `#[redbdber(newtype)]` roots;
- positional fields of tuple structs or nested paths.

Tuple-struct support remains deferred because tuple schemas contain child schema
references rather than named `SchemaEntry` values.

Payload fields do receive selectors. `#[redbdber(payload)]` excludes an
occurrence from its enclosing record comparator; it does not remove the field
from storage or schema identity and does not prevent the field value from being
an independent index key. Whether that value is indexable is checked by index
enrollment like any other field.

Generation does not imply standalone indexability. A field whose type is only
`RkyvAdmitted` can be named but cannot be enrolled as a direct physical key
until the index layer has a valid `Storable` key mapping.

## Index participation

Field projection is total. `from_owned` and `from_stored` always return the
declared field occurrence; neither returns `Option`.

Sparse participation belongs to an index binding. In particular,
`Field<R, Option<T>, M>` describes the complete optional field. The current
native contracts admit and compare `Option<T>` inside an archive but do not
provide a general standalone `Storable` implementation for `Option<T>`. A
sparse index may instead bind that selector to `T` and omit `None`, but the
selector itself must not silently impose that policy.

The schema entry carried by a selector supplies the canonical source field name
and occurrence metadata. It is not necessarily the physical index key schema:
an occurrence entry may contain `Order` or `Payload`, while the physical index
key uses the selected key type's standalone `Storable::SCHEMA`.

The archived projection is navigation, not a generic archived-to-index-key
conversion. Converting `&Archived<V>` into bytes accepted by a standalone key
contract remains part of index binding. The current traits do not provide a
uniform borrowed conversion to `V::Input` or `V::View`.

## Invariants

- A selector's root type is the record that declares the projected field.
- A selector's value type is the field's declared owned type.
- Same-typed sibling fields have different identity marker types.
- The schema entry, owned projection, and archived projection describe the same
  source field.
- The schema entry is referenced from the root's existing declaration-order
  entries slice.
- Selector method visibility is exactly the source field visibility.
- Index policy is not encoded into the record or selector.
- Persistent identity never depends on descriptor addresses or Rust type names.

## Implementation shape

The reusable descriptor has the following shape. Names beginning with
`__redbdber` represent documentation-hidden macro support.

```rust
pub struct Field<R: RkyvAdmitted, V: RkyvAdmitted, M> {
    entry: &'static SchemaEntry,
    from_owned: for<'a> fn(&'a R) -> &'a V,
    from_stored: for<'a> fn(&'a rkyv::Archived<R>) -> &'a rkyv::Archived<V>,
    marker: PhantomData<fn() -> M>,
}
```

A public `Human` record is expanded with a support namespace equivalent to:

```rust
#[doc(hidden)]
#[allow(missing_docs, non_snake_case, unreachable_pub)]
pub mod __redbdber_fields_Human {
    #[derive(Clone, Copy)]
    pub struct Fields {
        _private: (),
    }

    impl Fields {
        pub(super) const fn new() -> Self {
            Self { _private: () }
        }
    }

    #[allow(non_camel_case_types)]
    pub enum __redbdber_field_email {}
}

#[allow(dead_code, unreachable_pub)]
impl Human {
    /// Typed direct-field selectors for this record.
    pub const FIELDS: __redbdber_fields_Human::Fields =
        __redbdber_fields_Human::Fields::new();
}

#[allow(dead_code, non_snake_case, unreachable_pub)]
impl __redbdber_fields_Human::Fields {
    /// Selects the `email` field.
    pub const fn email(
        self,
    ) -> Field<Human, String, __redbdber_fields_Human::__redbdber_field_email> {
        Field::__from_generated(
            0,
            |human: &Human| &human.email,
            |human: &rkyv::Archived<Human>| &human.email,
        )
    }
}
```

The real expansion derives support-module and marker identifiers without case
folding, copies record visibility to the module, makes markers public within
that module, and copies field visibility to selector methods. It permits unused
records and restricted selectors, isolates generated naming from caller lint
policy, documents caller-facing generated items, and uses the field's
declaration index even when comparison positions differ.

## Design decisions to make

- Define the relationship between source value `V`, physical index key `I`,
  and `I::Input`. This includes whether the first implementation accepts only
  exact owned mappings or supports borrowed alternatives such as `String` to
  `str`.
- Define how index maintenance converts `&Archived<V>` to the standalone key
  encoding. The main choices are reconstructing only `V`, adding a dedicated
  archived-key bridge, or constraining the initially supported mappings.
- Define sparse optional semantics, including whether sparse binding is
  explicit, how `None` is queried, and how it contributes to index identity.
- Decide whether a selector identity is retained in the statically enrolled map
  type for compile-time membership checks or consumed and erased when the index
  definition is built.

## Research questions to resolve

- Measure field-only reconstruction during removal, replacement, and backfill
  against direct archived-key encoding for the supported native key types.
- Prototype the chosen source-to-key mapping across scalar, string, structural,
  and optional fields before fixing the public index-enrollment signature.
