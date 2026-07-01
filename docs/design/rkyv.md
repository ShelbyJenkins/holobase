# Rkyv Direct-Path Admission: Implementation Guide

This guide describes how to admit rkyv-backed logical keys and values onto the direct redb-backed
zero-copy path. It keeps the attribute macro thin and pushes everything else into `rkyv.rs`.

The design is built on one idea: **self-registration**. A type earns its place on the rkyv path by
going through the attribute macro, which makes the type check *itself* and declare *itself* a
member. Nothing ever walks a type's internals from the outside. The whole-graph alignment guarantee
falls out of many small local self-checks plus a membership requirement on fields — not from a
central recursive descent, which stable Rust cannot express anyway (Appendix A explains why).

Two roles:

- `rkyv.rs` owns the membership marker, the alignment self-check, the audited floor of foreign
  types, and the codec admission bounds.
- The attribute macro owns only the one thing ordinary code cannot do: read a struct or enum and
  list its field/variant payload types.

The path is fail-closed. A type is admitted only if the library can prove, at compile time, that
its archived root and every reachable archived object can be safely viewed from byte-aligned
storage. Runtime rkyv validation is still mandatory for the actual stored bytes.

---

## 0. The model in one paragraph

Every type that goes through `#[rkyv_value]`/`#[rkyv_key]` gets two things emitted at its own
definition: an `unsafe impl RkyvAdmitted for It {}` (a bare membership tag) and a `const` that
asserts *its own* archived root has alignment 1. Its fields are required to be `RkyvAdmitted` too,
via a plain `where`-clause. A field that is another annotated type already checked itself at *its*
definition, so the parent never inspects it — it only requires membership. A field that is a
container (`Vec`, `Option`, ...) reduces, through a small fixed set of container impls, to a
membership requirement on the element type. The recursion the old design tried to perform centrally
is thereby distributed: each node self-checks once, each edge requires the child to be a member, and
the union of local checks covers the graph. The only things registered by hand are the types you do
not own but want to nest — scoped to exactly what redb stores.

---

## 1. Invariant

The direct redb-backed rkyv path requires:

```text
For payload type T, Archived<T> and every archived object reachable from it
must have alignment 1.
```

This is stronger than memory safety. Safe `rkyv::access` already protects memory safety at runtime.
The compile-time gate prevents *placement-dependent* behavior: the same stored bytes must not
validate at one redb slice address and fail at another only because of address alignment. redb
returns the exact stored bytes but gives no per-value alignment contract for the address of that
slice, so an archive whose reads depend on alignment could succeed in testing (aligned offset) and
fail in production (unaligned offset). Requiring alignment-1 everywhere makes redb's placement
irrelevant to whether a read succeeds.

The invariant covers the root archived value, struct fields, enum payloads, vector elements, boxed
targets, map keys and values, set elements, and (only if explicitly audited) wrapper outputs and
manual archived representations.

---

## 2. How the proof is distributed

The guarantee rests on one structural fact and one requirement.

**Fact (inline data folds upward).** A Rust type's alignment is at least the alignment of anything
stored inline in it: `align_of::<S>() >= align_of::<F>()` for every inline field `F`. rkyv stores
struct fields, enum payloads, array elements, and tuple elements inline in the archived parent. So
one assertion — `align_of::<Archived<S>>() == 1` — proves that every *inline* archived sub-object of
`S` has alignment 1. No descent into inline structure is needed; the max rule already did it.

**Requirement (out-of-line data is reached only through admitted elements).** Vector elements,
boxed targets, string bytes, and map/set contents live elsewhere in the archive, reached by a
relative pointer. Each such element type is required, by a `where`-clause, to be `RkyvAdmitted`. And
every admitted type has its own archived root checked: annotated types check themselves at their
definition (the macro emits the assertion); floor types are checked by a witness next to their impl.

Put together, by induction over the finite admission graph:

> If every admitted type's archived root is asserted alignment 1, and admission of any container
> requires admission of its out-of-line element types, then every archived object reachable from an
> admitted root has alignment 1.

The base case is each leaf's self-check; the inductive step is "a type is fine if its own root is
fine (covering inline data) and its out-of-line element types are admitted (hence self-checked)."
The container impls supply the one-level peel edges from a container to its element type; annotated
user types are terminals that already checked themselves. There is no central traversal, because
none can be written (Appendix A).

---

## 3. Where each responsibility lives

```text
rkyv.rs:
    defines RkyvAdmitted (a bare membership marker)
    defines assert_root_align_1 (a free const fn: the self-check)
    provides audited floor impls for foreign types, each with a witness
    provides RkyvKey (adds compare_archived) for ordered keys
    gates RkyvCodec value/key impls on RkyvAdmitted / RkyvKey
    forces assert_root_align_1 inside view / compare
    optionally exposes thin doc-hidden emission macros

attribute macro:
    parses structs/enums
    rejects rkyv customizations that would defeat the self-check
    collects direct field/variant payload types
    emits `unsafe impl RkyvAdmitted for It where <fields>: RkyvAdmitted {}`
    emits an eager `const` self-check for concrete types
    (for keys) emits `impl RkyvKey for It {}`

tests:
    compile-fail tests for over-alignment / non-membership / rejected inputs
    runtime tests for corruption and key compare behavior
```

The macro never walks nested types, inspects container internals, or writes `align_of` checks. The
alignment max rule, the container impls, and the membership graph do that.

---

## 4. The `RkyvAdmitted` marker and the self-check

Add a bare, payload-side unsafe marker. It carries no proof and no associated items — it is purely
"this type went through admission." Implement it on the payload type, never on the archived type
(that keeps the macro from ever naming rkyv's archived type, so archived naming conventions and
`#[rkyv(archived = ...)]` renames are irrelevant here).

The alignment check lives in a free `const fn`, not on the trait. Keeping it separate is the point:
the trait answers "are you a member," the function answers "is your archived root aligned," and the
two never entangle.

Note what the bare marker buys: because `RkyvAdmitted` does not require `::rkyv::Archive`, the floor
and macro impls do not need to thread `X: ::rkyv::Archive` through every `where`-clause. Archive-ness
is enforced exactly where it is used — the witnesses (`assert_root_align_1` requires it), the
`#[derive(Archive)]` on annotated types, and the codec's serialization bounds.

---

## 5. The floor: types you do not own

The only hand-written admissions are for types you cannot annotate — scalars, `String`, containers,
`PhantomData`. This is a fixed, tiny set that does **not** grow with your domain model: every struct
and enum you write registers itself through the macro (section 8). v1 scopes the floor to exactly
redb's `Value` palette, so "what can I nest in a stored type" is the same question as "what does
redb store."

Each impl is an audit claim; the witness next to it turns the claim into a machine-checked one,
which matters because a floor type can be reached *only* out of line (e.g. a `u64` inside `Vec<u64>`
with no struct inlining a `u64`), where its alignment would otherwise never be forced.

### Containers

A container's `T: RkyvAdmitted` bound is the one-level peel edge that forces the element to be
admitted (and hence self-checked). Whether a witness is meaningful depends on how rkyv stores the
archived contents:

- **Out-of-line** (`Vec`, and later `Box`, maps, sets): the archived header is a relative pointer
  plus length, whose alignment is element-type-independent and alignment 1 under the unaligned
  config. One concrete witness validates the header for *all* element types. Add a witness.
- **Inline** (`Option`, `[T; N]`, tuples): the archived root alignment equals the max of its payload
  alignments, which bubbles into any containing root and rides on each payload's own self-check. A
  concrete witness would prove only one instantiation and give false confidence, so add **none**.

Twelve tuple arities mirror redb, which implements `Value` for tuples up to `(T0, .., T11)`. The
arity here bounds only how large a *tuple payload* may be, not how many fields a struct may have:
struct field counts are unbounded because the macro emits a `where`-clause, not a tuple.

### That is the whole v1 floor

`Box`, `Result`, maps, and sets are out of scope for v1 (redb has no `Value` impl for them) and are
added the same way when the envelope is widened: an `unsafe impl` with a
`where <params>: RkyvAdmitted` clause, plus a header witness for out-of-line containers. For
example:

```rust
unsafe impl<K: RkyvAdmitted, V: RkyvAdmitted> RkyvAdmitted for std::collections::BTreeMap<K, V> {}
const _: () = assert_root_align_1::<std::collections::BTreeMap<u8, u8>>();
```

Never admit `Rc`, `Arc`, `Weak`, shared-pointer graphs, raw pointers, references, or
interior-mutability/synchronization types without a specific audit and a concrete reason.

---

## 6. `RkyvKey` and comparison

Keys need more than membership: an order. `RkyvKey` requires `RkyvAdmitted` and `Ord`, and supplies
`compare_archived` (default: deserialize both sides and compare via `Ord`; override to order on
archived fields directly).

 
---

## 7. Gate `RkyvCodec`

The value codec requires membership and forces the self-check inside `view`. The `const { .. }`
block guarantees compile-time evaluation for the concrete `T` at monomorphization — this is what
carries *generic* instantiations, whose root is not forced anywhere else (see section 12). The extra
`::rkyv::Archived<T>: Sized` bound is needed to call `assert_root_align_1` now that the marker no
longer implies `Archive`/`Sized`; it holds for every admitted type.

 

The key impl requires `RkyvKey` and forces the same self-check:

 
Runtime access must continue to go through `rkyv::access`. The alignment self-check is not a
replacement for byte validation.

---

## 8. The attribute macro

The macro's one fundamental job is syntax inspection: collect the direct field/variant payload types
and hand them to a helper macro as a flat list. It never inspects those types.

### Optional helper macros in `rkyv.rs`

These keep the proc macro tiny and keep the generated shape defined in `rkyv.rs` rather than in
`quote!`. Export them so downstream expansions can call them.

The real macro may need several forms to preserve lifetimes, const generics, defaults, and user
where-clauses. Keep that complexity in the helper macros and the proc-macro emission format, not in
handwritten impl bodies.

### Emission

For a struct:

```rust
#[rkyv_value]
struct ScheduledJob {
    id: u64,
    name: String,
    deps: Vec<JobId>,
}
```

emit:

```rust
#[derive(::rkyv::Archive, ::rkyv::Serialize, ::rkyv::Deserialize)]
struct ScheduledJob {
    id: u64,
    name: String,
    deps: Vec<JobId>,
}

::redbdber::__redbdber_rkyv_admit! {
    type(ScheduledJob);
    fields(u64, String, Vec<JobId>);
}
```

`Vec<JobId>: RkyvAdmitted` reduces through the `Vec` impl to `JobId: RkyvAdmitted`, which `JobId`'s
own `#[rkyv_value]` provided — and `JobId` self-checked its alignment at its own definition. The
parent never looked inside `JobId`. Bounding every field type (including inline ones like `u64`) is
uniform and always correct: redundant for inline fields, essential for out-of-line ones, and the
macro never needs to classify containers.

For an enum, flatten every variant payload type:

```rust
#[rkyv_value]
enum JobEvent {
    Started { id: u64, worker: String },
    Finished(u64),
    Cancelled,
}
```

emit `__redbdber_rkyv_admit! { type(JobEvent); fields(u64, String, u64); }`. Duplicate field types
are harmless; deduplicate for nicer output if you like, but correctness never depends on it.

For a key:

```rust
#[rkyv_key]
struct JobId(u64);
```

emit the derives plus `__redbdber_rkyv_admit_key! { type(JobId); fields(u64); }`.

---

## 9. Macro input validation

The macro should accept ordinary named/tuple/unit structs, ordinary enums (named/tuple/unit
variants), and non-recursive generic structs/enums (with use-site self-check forcing).

It should reject, by default: unions; rkyv field wrappers (`#[rkyv(with = ...)]`); rkyv
archive-as/custom-archive attributes; manual archive mode controlled outside this macro;
non-`'static` borrowed payload designs; and unknown repr/archive alignment overrides.

The reason is not that these always fail elsewhere — some compile while proving the wrong graph. The
self-check assumes:

```text
source field type F corresponds to the normal archived graph for F
```

A wrapper breaks that assumption:

```rust
#[rkyv_value]
struct Foo {
    #[rkyv(with = SomeWrapper)]
    value: u64,
}
```

The emitted bound `u64: RkyvAdmitted` describes `u64`'s normal archived form, but the actual archived
field is controlled by `SomeWrapper`. The root self-check gives *partial* protection here: the
wrapper's archived output is stored inline in `ArchivedFoo`, so an over-aligned wrapper output raises
`Foo`'s root alignment and the self-check catches it. What it cannot catch is a wrapper whose header
is alignment 1 but whose *out-of-line* data needs stronger alignment. Because that residual case
exists, reject wrappers by default; support them later only through explicit audited wrapper proofs.

---

## 10. Supported type envelope

The rule is short, because self-registration handles the interesting types automatically:

> **v1 rule.** A payload is admissible if and only if every field and element type, recursively, is
> in v1's floor (section 5: redb's scalar palette, `String`, `Option`/`Vec`/`[T; N]`/tuples,
> `PhantomData`), another `#[rkyv_value]`/`#[rkyv_key]`-annotated type, or reducible to those.
> Everything else fails closed.

The floor is a fixed, small set of types you do not own. Everything you *do* own — every struct and
enum, arbitrarily nested — rides self-registration for free and never appears in any list. Widening
the envelope past redb's palette is a local change in `rkyv.rs` (one `unsafe impl` plus, for
out-of-line containers, one witness); the macro never changes.

### Key-specific gaps

A stored type can be a value but not a key. As in redb, keys are the ordered subset: on the rkyv
path a key additionally requires `RkyvKey` (currently `Ord`, plus a deserialize back to `T` for the
default comparator), and any `compare_archived` override must agree with logical `Ord`. Malformed
key bytes panic during `compare`, because redb's compare is infallible. Within the palette:

- `f32` and `f64` are values but not keys (no total order — redb does not make them keys either);
- any domain type whose archived-field ordering would disagree with its logical `Ord` must supply an
  audited `compare_archived` or stay value-only.

---

## 11. Recursive type policy

Recursive types fail closed in v1.

```rust
#[rkyv_value]
struct Node {
    children: Vec<Node>,
}

// mutually recursive, using only in-envelope containers
#[rkyv_value]
struct Ping {
    pongs: Vec<Pong>,
}

#[rkyv_value]
struct Pong {
    pings: Vec<Ping>,
}
```

`Node`'s eager self-check `assert_root_align_1::<Node>()` *passes* — the archived root inlines a
`Vec` header (alignment 1). The failure is in membership: `Node: RkyvAdmitted` requires
`Vec<Node>: RkyvAdmitted`, which requires `Node: RkyvAdmitted`. Because `RkyvAdmitted` is a normal
(non-coinductive) trait, this is a trait-resolution cycle. The impl definition itself compiles (its
`where`-clause is only checked when the impl is used to satisfy a bound); the cycle surfaces the
moment `Node` is stored — used through `RkyvCodec` or nested in another admitted type — as a
compile-time overflow/cycle error. That is the fail-closed behavior we want. If a friendlier
diagnostic is desired, detect direct self-reference in the proc macro and emit a targeted error.

Supporting recursive archived graphs later requires a different strategy: a dedicated audited
recursive marker, a cycle-aware derive, or the runtime aligned-copy path (Appendix B), which sides
step the membership graph entirely.

---

## 12. Generic type policy

For generic payloads:

```rust
#[rkyv_value]
struct Page<T> {
    items: Vec<T>,
}
```

emit a generic impl with no eager self-check:

```rust
unsafe impl<T> RkyvAdmitted for Page<T>
where
    Vec<T>: RkyvAdmitted,
{}
```

Do not expect a failure at the attribute invocation for every possible `T` — there is no concrete
`T` yet. The check happens at a concrete use site: through `RkyvCodec`, `const { assert_root_align_1::<Page<Concrete>>() }`
forces the instantiation's root (checking any inline `Concrete`-typed field via the max rule), and
the bound `Vec<Concrete>: RkyvAdmitted` forces `Concrete` to be admitted (whose own root was checked
at *its* definition if annotated, or by a floor witness). A bad instantiation fails to compile at
the use site.

---

## 13. Runtime validation remains mandatory

Every read must use safe rkyv access:

```rust
::rkyv::access::<::rkyv::Archived<T>, ::rkyv::rancor::Error>(bytes)
```

The self-check proves alignment, not byte validity. Runtime validation catches corruption,
truncation, invalid relative pointers, invalid enum tags, invalid string data, schema drift visible
to bytecheck, and wrong-bytes-under-the-right-table. Key comparison is infallible from redb's
perspective, so malformed key bytes panic during `compare` (`.expect(...)`).

---

## 14. Persistent format policy

The direct rkyv format contract must pin: rkyv version; rkyv feature set; little-endian setting;
32-bit pointer-width setting; unaligned setting; the archived layout of every stored type; and
logical type/table names. Changing an encoding-relevant rkyv setting or changing archived layout
incompatibly requires either a migration or a new logical type/table name. redb sees logical values
as opaque bytes and will not distinguish rkyv schema versions for you.

The floor witnesses are also the tripwire for the pinned config: if a future rkyv upgrade changes an
archived representation's alignment, the corresponding `assert_root_align_1` witness fails to
compile, forcing a deliberate re-audit rather than a silent format change.

---

## 15. Compile-fail test plan

Use trybuild or equivalent.

**Over-aligned root** — must fail via the eager self-check:

```rust
#[rkyv_value]
#[repr(align(8))]
struct BigAlignRoot {
    value: u64,
}
```

**Field type is not a member** — must fail via the `where`-clause:

```rust
struct NotAnnotated { value: u64 }

#[rkyv_value]
struct UsesNotAnnotated { field: NotAnnotated }
```

**Vector element is not a member** — must fail via `Vec<NotAnnotated>: RkyvAdmitted`:

```rust
struct NotAnnotated { value: u64 }

#[rkyv_value]
struct UsesVec { values: Vec<NotAnnotated> }
```

**Unsupported wrapper** — must be rejected by the macro before emission:

```rust
#[rkyv_value]
struct Wrapped {
    #[rkyv(with = SomeWrapper)]
    value: u64,
}
```

**Recursive graph** — must fail as a membership cycle when stored:

```rust
#[rkyv_value]
struct Node { children: Vec<Node> }
```

**Generic bad instantiation** — must fail at the use site:

```rust
#[rkyv_value]
struct Page<T> { items: Vec<T> }

struct NotAnnotated;
type Bad = Encoded<Page<NotAnnotated>, RkyvCodec>;
```

**Optional tripwire guard** — a fixture that asserts a deliberately-wrong alignment through
`assert_root_align_1` and confirms it fails, documenting that a bad audit cannot compile silently.

---

## 16. Runtime test plan

- **Round trip:** insert an rkyv value; read through `LogicalAccess::view`; convert through
  `to_owned`; assert equality.
- **Corrupt bytes:** serialize a valid value; truncate or mutate; call `RkyvCodec::view`; expect
  `CodecError` with `CodecPhase::View`.
- **Key compare malformed bytes:** call the key `compare` with malformed bytes; expect a panic.
- **Key order compatibility:** for every `#[rkyv_key]` type (especially with a `compare_archived`
  override), for many `a`/`b`, compare encoded bytes through `KeyCodec` and logical values through
  `Ord`, and assert the same ordering.

---

## 17. Rollout order

6. Implement the attribute macro for plain structs/enums only, emitting a flat field list.
7. Reject wrappers/custom-archive inputs by default.
8. Add compile-fail tests (including the wrapper and recursion cases).
9. Add runtime corruption and round-trip tests.
10. Widen the floor past redb's palette (`Box`, `Result`, `BTreeMap`, ...) only if needed, and only
    after auditing each archived layout and adding a witness for out-of-line ones.

---

## Appendix A — Why the floor cannot be deleted

The recurring question is: if alignment is just a const check, why keep a hand-written list of
primitives at all? Because closing the *out-of-line* case at compile time needs an operation stable
Rust does not provide, and the list is what stands in for it.

A single `align_of::<Archived<T>>()` is inherently inline-only. `ArchivedVec<E>` reports the
alignment of its *header* (a relative pointer plus length, always 1 under the unaligned config), not
of the elements it points at, which live elsewhere in the buffer. To check element alignment you
must go from the type `Vec<E>` to the type `E` and recurse. Two facts make that impossible to do
generically:

- **No reflection.** Nothing in Rust or rkyv, on stable or nightly, yields "the set of out-of-line
  payload types a container points at" as a type-level list you can iterate. `Vec<E>` → `E`,
  `BTreeMap<K,V>` → `K` and `V`, `Box<E>` → `E` are *different* projections, one per constructor,
  known only to that constructor's author. There is no `trait Archive { type OutOfLinePayloads; }`.
  So the "extract the element and recurse" step must be *written*, once per container, and writing
  it is exactly the container impl: `unsafe impl<T: RkyvAdmitted> RkyvAdmitted for Vec<T> {}`, whose
  bound is the recursion edge.
- **Recursion must terminate.** Once the `Vec` impl recurses via `where T: RkyvAdmitted`, the chain
  has to bottom out. `Vec<u64>` demands `u64: RkyvAdmitted`, so `u64` must carry the marker — a leaf
  impl. You cannot cover all leaves with one blanket impl while special-casing containers: that is
  specialization (nightly-only, and unsound for this kind of const/lifetime-dependent reasoning),
  and you cannot bound a blanket impl on a const predicate anyway (there is no
  `where align_of::<Archived<T>>() == 1` — where-clauses are trait bounds, not boolean consts). The
  alignment fact can only be *asserted inside* an impl (or next to it as a witness), which requires
  the impl to already exist for that type. The leaf list is that set of base-case impls.

A macro does not escape this. Expanding `#[rkyv_value] struct Job { deps: Vec<Foo> }`, the macro
holds the tokens `Vec < Foo >` but not `Foo`'s definition — that lives elsewhere, possibly in
another crate. It cannot open `Foo` and recurse; its only move is to emit a deferred bound and let
something check it later. The mechanism that resolves deferred per-type facts transitively across
independent expansions and crates is a trait; rebuilding it as a hand-rolled naming convention is
strictly worse (no coherence, no orphan rules, silent success on a typo, breaks across crates). A
macro *can* carry the base case as token-matched arms instead of leaf impls, but that trades
"write an impl per scalar" for "anticipate every spelling of each scalar" (`u64`, `std::primitive::u64`,
a `type` alias, a re-export) — token matching sees spellings; trait resolution sees identity.

The self-registration model in this guide is the best that structure allows on stable: it makes the
recursion *unnecessary for the types you own* (each self-checks and self-registers, so parents only
require membership), which removes the entire user-facing list. What remains is a fixed floor of
foreign types as the base case — the ~15 scalars, `String`, `PhantomData`, and a few containers. That
floor is load-bearing and irreducible; it does not grow with your domain model. The only way to have
*zero* declarations is to not need the compile-time proof at all — Appendix B.

## Appendix B — Alternative: runtime aligned-copy (not the chosen design)

If the floor is a dealbreaker, there is a second stable-Rust fixed point that needs no marker, no
floor, and no macro-emitted bounds, at the cost of the compile-time guarantee and unconditional
zero-copy. Instead of *proving* out-of-line alignment, *guarantee* it by placement: copy redb's
bytes into an aligned buffer before access. This supports any rkyv type, because you control the base
alignment.

Keep zero-copy for the common case with a hybrid `view`: attempt a direct borrow of redb's bytes; if
bytecheck rejects it (misalignment *or* corruption), copy into an `AlignedVec` and try once more.
Valid data always ends in success — directly when redb's offset satisfies the archive, via the copy
otherwise; corrupt data fails both attempts and returns an error. The outcome is placement-independent;
only cost varies. Under the unaligned feature the overwhelmingly common archived graph is alignment 1
everywhere, so the direct borrow essentially always succeeds and the copy branch never fires.

```rust
fn view(bytes: &[u8]) -> Result<Self::View<'_>, CodecError> {
    match ::rkyv::access::<::rkyv::Archived<T>, ::rkyv::rancor::Error>(bytes) {
        Ok(archived) => Ok(borrowed(archived)),          // redb placed it aligned → borrow
        Err(_) => { /* copy into AlignedVec, access from there, return an owned/Cow view */ }
    }
}
```

Two caveats keep this honest. The `View<'_>` type must change if a copy can happen — a borrow of
redb's bytes and a borrow of a local `AlignedVec` have different lifetimes, so the copy path returns
an owned or `Cow`-like handle rather than a bare `&Archived<T>`. And keys hit `access` on the hot
compare path, so align-greater-than-1 keys would copy per comparison — though simple keys are almost
always alignment 1 and never copy.

This trades "misalignment is a compile error" for "misalignment is a transparent memcpy," and in
exchange deletes `RkyvAdmitted`, the floor, and every macro-emitted bound. It is the right choice
when zero hand-written declarations matter more than the compile-time placement guarantee; the
chosen design is the right choice when that guarantee is worth a fixed, small floor.

---

## Final rule

```text
A rkyv value/key is supported if every direct field or enum payload type is:
    a v1 floor type (redb scalar, String, Option/Vec/array/tuple, PhantomData),
    or another annotated user type,
    or reducible to those through the container impls.

Your own types register themselves by wearing the attribute.
Everything else fails closed.
```

Sufficiency is section 2: the alignment max rule discharges all inline archived data through each
type's single root self-check, and the membership graph plus per-type root forcing discharges all
out-of-line archived data. That gives a thin macro, a library that is a bare marker plus a free
assertion plus a fixed floor, and a conservative direct zero-copy path that does not depend on redb
returning aligned byte slices.