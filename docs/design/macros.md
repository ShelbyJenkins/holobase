# `redbdber-derive`: Implementation Plan (single attribute)

This supersedes the two-attribute (`rkyv_value` / `rkyv_key`) plan. The runtime mechanics are
unchanged — `RkyvAdmitted` + `assert_root_align_1` + the floor, the facade routing through
`::redbdber::rkyv`, and the `NativeNewtype` path already in `newtype.rs`. What changes is the macro
surface: **one attribute, `#[redbdber(...)]`, with a required storage category per role.**

## Why one attribute, and why a required category

Two requirements from the discussion pin the design:

- **Native must be discoverable.** If `#[value]` silently defaulted to rkyv, nobody would find the
  compact `native` path for scalar-newtype keys. So the category is **required** — there is no bare
  `#[redbdber(value)]`. You write `value(native)` or `value(encoded)`. `encoded` alone defaults to
  `rkyv`, so the encoded common case stays short without hiding the choice between native and encoded.
- **`value` and `key` on the same storage kind must dedup, not error.** Emitting `RkyvAdmitted` (or
  `#[derive(Archive)]`) twice is a hard duplicate-impl error, so if both roles appear for one kind,
  exactly one must be emitted. That "emit once" is only safe when both roles are parsed together —
  two separate attribute macros cannot reliably strip a sibling and merge. Hence **one attribute**:
  all roles land in one argument list, and dedup is a fold.

The vocabulary matches the runtime: `encoded` ↔ `Encoded<T, C>` ↔ the `Rkyv<T>`/`Json<T>` table
aliases; `native` ↔ the bare `NativeNewtype` path (used unwrapped in tables).

## Grammar

```text
#[redbdber( SPEC, SPEC, ... )]

SPEC     := ROLE "(" CATEGORY ")"
ROLE     := value | key
CATEGORY := native
          | encoded                 // == encoded(rkyv)
          | encoded( FORMAT )
FORMAT   := rkyv | serde_json       // serde_json is deferred; see §12
```

Examples:

```rust
#[redbdber(key(native))]                              // native key (native gives value too)
struct JobId(u64);

#[redbdber(value(encoded))]                           // rkyv value
struct Job { id: JobId, name: String }

#[redbdber(key(encoded), value(encoded))]            // dedup -> one rkyv admission + RkyvKey
struct Thing(u64);

#[redbdber(value(native), value(encoded))]           // both: native (bare) AND rkyv (Rkyv<T>)
struct UserId(u64);

#[redbdber(key(encoded), value(encoded(serde_json)))] // rkyv key + json value (serde_json = §12)
struct AuditId(u64);
```

Normalization is a `Map<StorageKind, Role>` with **`Key` dominating `Value`** per kind:

```text
Value + Value => Value
Value + Key   => Key
Key   + Value => Key
Key   + Key   => Key
```

A bare `#[redbdber]` / `#[redbdber()]` is an error — the discovery mechanism (see §10).

### Attribute naming

The macro is exported as `redbdber`, so the spelling above (`#[redbdber(...)]`) requires
`use redbdber::redbdber;` in the module, or the path form `#[redbdber::redbdber(...)]`. If the
stutter bothers you, name the proc-macro fn something distinct (e.g. `store`) and it becomes
`#[redbdber::store(...)]` with no import — the plan is identical otherwise. Examples below use the
`#[redbdber(...)]` form.

---

## 1. Facade — `crates/redbdber/src/lib.rs`

Unchanged from the previous revision except the re-export is now the single `redbdber` attribute, and
`__private` grows the native-path items the macro references.

```rust
// Makes generated `::redbdber::…` paths resolve when the attribute is used inside this crate
// (unit tests, dogfooded internal types). trybuild fixtures are separate crates and unaffected.
extern crate self as redbdber;

pub mod api;
pub mod database;
pub mod key;
pub mod logical;

// Facade: generated code touches rkyv/serde only through these, pinning versions for the format.
pub use rkyv;
pub use serde;

#[cfg(feature = "derive")]
pub use redbdber_derive::redbdber;

// Encoded-path aliases. Native newtypes are used *bare* in tables (see §9); `Native<T>` is an
// optional identity alias purely for symmetry/readability at table definitions.
pub type Rkyv<T> = logical::encoded::Encoded<T, logical::encoding::rkyv::RkyvCodec>;
pub type Native<T> = T;

#[doc(hidden)]
pub mod __private {
    // rkyv path
    pub use crate::logical::encoding::rkyv::{assert_root_align_1, RkyvAdmitted, RkyvKey};
    // native path
    pub use crate::logical::encoding::native::NativeCodec;
    pub use crate::logical::encoding::newtype::NativeNewtype;
    // shared codec surface referenced inside generated native impl bodies
    pub use crate::logical::{CodecError, ValueCodec};
}
```

`Cargo.toml` is unchanged: optional `redbdber-derive` dep behind a `derive` feature.

---

## 2. Runtime — `rkyv.rs` and friends

No mechanism changes. As before: delete the old helper `macro_rules!`; make `RkyvValue` a blanket
over admission so the macro never emits it:

```rust
pub trait RkyvValue: RkyvAdmitted + ::rkyv::Archive + Sized + 'static {}
impl<T> RkyvValue for T where T: RkyvAdmitted + ::rkyv::Archive + Sized + 'static {}
```

`RkyvKey` keeps `RkyvKey: RkyvAdmitted + ::rkyv::Archive + Sized + Ord` with
`where Archived<Self>: Deserialize<Self, HighDeserializer<Error>>`. `RkyvCodec` gates on
`RkyvAdmitted`/`RkyvKey` and forces `const { assert_root_align_1::<T>() }` in `view`/`compare`. The
floor (redb's palette, inline-vs-out-of-line witnesses) is as specified in the admission guide.

`newtype.rs` already provides `NativeNewtype` and the blanket `NativeCodec` value/key impls that
delegate to the wrapped repr — the macro only needs to emit `impl NativeNewtype for T`.

---

## 3. Derive crate structure

```txt
crates/redbdber-derive/src/
├── lib.rs        # the single #[proc_macro_attribute] shim
├── model.rs      # Role, StorageKind, Spec parsing, Plan fold, Input + newtype_field
├── fields.rs     # collect all field types (for rkyv admission bounds)
├── validate.rs   # per-kind rejections (+ the two parse-bug fixes)
└── expand.rs     # per-kind emission: derive union + native driver + rkyv driver
```

`lib.rs` stays a thin boundary (no logic touches `proc_macro` types except here):

```rust
extern crate proc_macro;

mod expand;
mod fields;
mod model;
mod validate;

#[proc_macro_attribute]
pub fn redbdber(
    attr: proc_macro::TokenStream,
    item: proc_macro::TokenStream,
) -> proc_macro::TokenStream {
    let plan = match crate::model::Plan::parse(attr.into()) {
        Ok(plan) => plan,
        Err(error) => return error.into_compile_error().into(),
    };

    let derive_input = match syn::parse::<syn::DeriveInput>(item) {
        Ok(di) => di,
        Err(error) => return error.into_compile_error().into(),
    };

    let out = crate::validate::validate(&derive_input, &plan)
        .and_then(|()| crate::expand::expand(&crate::model::Input::from(derive_input), &plan));

    match out {
        Ok(tokens) => tokens.into(),
        Err(error) => error.into_compile_error().into(),
    }
}
```

Parsing the plan first means the discovery error fires even on a malformed item.

---

## 4. `model.rs` — parsing and normalization

```rust
use std::collections::BTreeMap;
use syn::parse::{Parse, ParseStream, Parser};
use syn::spanned::Spanned;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Role {
    Value,
    Key,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum StorageKind {
    Native,
    Rkyv,
    SerdeJson,
}

const DISCOVERY: &str = "\
`#[redbdber(...)]` needs at least one storage spec — there is no default codec, so the category is \
required (this is deliberate, so `native` stays discoverable):
  #[redbdber(key(native))]                 // compact bytes for a scalar newtype
  #[redbdber(value(encoded))]              // encoded; `encoded` defaults to rkyv
  #[redbdber(value(encoded(serde_json)))]  // encoded via serde_json";

struct Spec {
    role: Role,
    kind: StorageKind,
}

impl Parse for Spec {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let role_ident: syn::Ident = input.parse()?;
        let role = match role_ident.to_string().as_str() {
            "value" => Role::Value,
            "key" => Role::Key,
            other => {
                return Err(syn::Error::new(
                    role_ident.span(),
                    format!("expected `value` or `key`, found `{other}`"),
                ));
            }
        };

        let category;
        syn::parenthesized!(category in input); // role( ... )

        let cat_ident: syn::Ident = category.parse()?;
        let kind = match cat_ident.to_string().as_str() {
            "native" => {
                if !category.is_empty() {
                    return Err(category.error("`native` takes no format argument"));
                }
                StorageKind::Native
            }
            "encoded" => {
                if category.is_empty() {
                    StorageKind::Rkyv // `encoded` == `encoded(rkyv)`
                } else {
                    let format;
                    syn::parenthesized!(format in category); // encoded( ... )
                    let fmt: syn::Ident = format.parse()?;
                    match fmt.to_string().as_str() {
                        "rkyv" => StorageKind::Rkyv,
                        "serde_json" => StorageKind::SerdeJson,
                        other => {
                            return Err(syn::Error::new(
                                fmt.span(),
                                format!("unknown encoded format `{other}`; expected `rkyv` or `serde_json`"),
                            ));
                        }
                    }
                }
            }
            other => {
                return Err(syn::Error::new(
                    cat_ident.span(),
                    format!("expected `native` or `encoded`, found `{other}`"),
                ));
            }
        };

        Ok(Spec { role, kind })
    }
}

pub(crate) struct Plan {
    pub(crate) kinds: BTreeMap<StorageKind, Role>,
}

impl Plan {
    pub(crate) fn parse(attr: proc_macro2::TokenStream) -> syn::Result<Self> {
        let specs = syn::punctuated::Punctuated::<Spec, syn::Token![,]>::parse_terminated
            .parse2(attr)?;

        if specs.is_empty() {
            return Err(syn::Error::new(proc_macro2::Span::call_site(), DISCOVERY));
        }

        let mut kinds: BTreeMap<StorageKind, Role> = BTreeMap::new();
        for spec in specs {
            kinds
                .entry(spec.kind)
                .and_modify(|role| {
                    if spec.role == Role::Key {
                        *role = Role::Key; // Key dominates Value per kind
                    }
                })
                .or_insert(spec.role);
        }

        Ok(Plan { kinds })
    }
}

pub(crate) struct Input {
    pub(crate) ident: syn::Ident,
    pub(crate) generics: syn::Generics,
    pub(crate) field_types: Vec<syn::Type>,
    pub(crate) original: syn::DeriveInput,
}

impl From<syn::DeriveInput> for Input {
    fn from(original: syn::DeriveInput) -> Self {
        let field_types = crate::fields::collect(&original.data);
        Self {
            ident: original.ident.clone(),
            generics: original.generics.clone(),
            field_types,
            original,
        }
    }
}

impl Input {
    /// The native path requires exactly one field on a struct. Returns (field type, member) for
    /// codegen. Errors are the native shape rejections.
    pub(crate) fn newtype_field(&self) -> syn::Result<(syn::Type, syn::Member)> {
        let data = match &self.original.data {
            syn::Data::Struct(data) => data,
            syn::Data::Enum(_) => {
                return Err(syn::Error::new_spanned(
                    &self.ident,
                    "native storage requires a single-field struct; enums are not supported",
                ));
            }
            syn::Data::Union(_) => {
                return Err(syn::Error::new_spanned(
                    &self.ident,
                    "native storage does not support unions",
                ));
            }
        };

        let mut fields = data.fields.iter().enumerate();
        let (index, field) = fields.next().ok_or_else(|| {
            syn::Error::new_spanned(
                &self.ident,
                "native storage requires exactly one field (a newtype); this type has none",
            )
        })?;
        if fields.next().is_some() {
            return Err(syn::Error::new_spanned(
                &self.ident,
                "native storage requires exactly one field (a newtype); this type has more than one",
            ));
        }

        let member = match &field.ident {
            Some(name) => syn::Member::Named(name.clone()),
            None => syn::Member::Unnamed(syn::Index {
                index: index as u32,
                span: field.span(),
            }),
        };

        Ok((field.ty.clone(), member))
    }
}
```

---

## 5. `fields.rs` — collect field types (unchanged in spirit)

Only the return type simplifies to `Vec<Type>` (used for rkyv admission bounds); native uses
`Input::newtype_field` instead.

```rust
pub(crate) fn collect(data: &syn::Data) -> Vec<syn::Type> {
    let mut types = Vec::new();
    match data {
        syn::Data::Struct(data) => push(&mut types, &data.fields),
        syn::Data::Enum(data) => {
            for variant in &data.variants {
                push(&mut types, &variant.fields);
            }
        }
        syn::Data::Union(_) => {}
    }
    types
}

fn push(types: &mut Vec<syn::Type>, fields: &syn::Fields) {
    match fields {
        syn::Fields::Named(f) => types.extend(f.named.iter().map(|field| field.ty.clone())),
        syn::Fields::Unnamed(f) => types.extend(f.unnamed.iter().map(|field| field.ty.clone())),
        syn::Fields::Unit => {}
    }
}
```

---

## 6. `validate.rs` — per-kind rejections

Rules are gated on which kinds the plan requests. `native` demands a concrete single-field struct;
`encoded(rkyv)` allows generics but forbids the layout-affecting rkyv attributes and visible
alignment overrides that would make the alignment self-check unsound. The two `parse_nested_meta`
bugs from the previous revision are fixed: the greedy `meta.input.parse::<TokenStream>()` consumed
sibling meta items, letting a rejected key that wasn't first slip through.

```rust
use crate::model::{Plan, StorageKind};

pub(crate) fn validate(input: &syn::DeriveInput, plan: &Plan) -> syn::Result<()> {
    // Always: unions and borrowed (lifetime) payloads are unsupported on any path.
    if matches!(input.data, syn::Data::Union(_)) {
        return Err(syn::Error::new_spanned(&input.ident, "redbdber does not support unions"));
    }
    if let Some(lt) = input.generics.lifetimes().next() {
        return Err(syn::Error::new_spanned(
            lt,
            "redbdber payloads with lifetime parameters are not supported",
        ));
    }

    if plan.kinds.contains_key(&StorageKind::Native) {
        // Shape is enforced at codegen via Input::newtype_field; here we forbid generics, which the
        // v1 native path does not support (a native newtype is concrete).
        if let Some(param) = input.generics.type_params().next() {
            return Err(syn::Error::new_spanned(
                param,
                "native storage does not support generic type parameters",
            ));
        }
        if let Some(param) = input.generics.const_params().next() {
            return Err(syn::Error::new_spanned(
                param,
                "native storage does not support const generic parameters",
            ));
        }
    }

    if plan.kinds.contains_key(&StorageKind::Rkyv) {
        reject_repr_align(&input.attrs)?;
        reject_rkyv_attrs(&input.attrs)?;
        match &input.data {
            syn::Data::Struct(d) => reject_field_rkyv_attrs(&d.fields)?,
            syn::Data::Enum(d) => {
                for v in &d.variants {
                    reject_rkyv_attrs(&v.attrs)?;
                    reject_field_rkyv_attrs(&v.fields)?;
                }
            }
            syn::Data::Union(_) => {}
        }
    }

    Ok(())
}

fn reject_field_rkyv_attrs(fields: &syn::Fields) -> syn::Result<()> {
    let iter: Box<dyn Iterator<Item = &syn::Field>> = match fields {
        syn::Fields::Named(f) => Box::new(f.named.iter()),
        syn::Fields::Unnamed(f) => Box::new(f.unnamed.iter()),
        syn::Fields::Unit => Box::new(std::iter::empty()),
    };
    for field in iter {
        reject_rkyv_attrs(&field.attrs)?;
    }
    Ok(())
}

/// v1: reject the whole `#[rkyv(...)]` attribute. Simpler and strictly more fail-closed than an
/// allow-list, and it avoids the greedy-consume parse bug entirely. Users do not need `#[rkyv(...)]`
/// for the core path (redb sees the column as bytes; the archived type needs no own impls).
fn reject_rkyv_attrs(attrs: &[syn::Attribute]) -> syn::Result<()> {
    for attr in attrs {
        if attr.path().is_ident("rkyv") {
            return Err(syn::Error::new_spanned(
                attr,
                "custom #[rkyv(...)] attributes are not supported on redbdber payloads; the macro \
                 controls the rkyv archive layout to keep the alignment self-check sound",
            ));
        }
    }
    Ok(())
}

fn reject_repr_align(attrs: &[syn::Attribute]) -> syn::Result<()> {
    for attr in attrs {
        if !attr.path().is_ident("repr") {
            continue;
        }
        attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("align") {
                return Err(meta.error(
                    "#[repr(align(...))] is not supported on redbdber rkyv payloads",
                ));
            }
            // Consume only THIS entry's parenthesized payload (e.g. `packed(N)`), so the loop can
            // advance past the comma to the next repr entry — the greedy TokenStream parse would
            // eat siblings and let a later `align` slip through.
            if meta.input.peek(syn::token::Paren) {
                let content;
                syn::parenthesized!(content in meta.input);
                let _: proc_macro2::TokenStream = content.parse()?;
            }
            Ok(())
        })?;
    }
    Ok(())
}
```

Note: because a source `#[repr(align(N))]` does not reliably propagate to rkyv's generated archived
type, `reject_repr_align` is what makes the "over-aligned root" compile-fail test deterministic. To
exercise `assert_root_align_1` directly, use a type with an over-aligned *field* whose alignment
bubbles into the archived root.

---

## 7. `expand.rs` — per-kind emission

The item is re-emitted **once**, with the union of required derives prepended; then each kind's impls
are appended. Native contributes no derives (and no `Archive`); rkyv contributes the rkyv derives +
`#[rkyv(crate = ::redbdber::rkyv)]`; serde_json (§12) contributes serde derives. All emitted rkyv
references go through the `::redbdber::rkyv` facade so downstream needs no direct `rkyv` dependency.

```rust
use crate::model::{Input, Plan, Role, StorageKind};
use proc_macro2::TokenStream;
use quote::quote;

pub(crate) fn expand(input: &Input, plan: &Plan) -> syn::Result<TokenStream> {
    let original = &input.original;

    // 1. Derive union (emitted once on the item).
    let mut prelude = TokenStream::new();
    if plan.kinds.contains_key(&StorageKind::Rkyv) {
        prelude.extend(quote! {
            #[derive(
                ::redbdber::rkyv::Archive,
                ::redbdber::rkyv::Serialize,
                ::redbdber::rkyv::Deserialize,
            )]
            #[rkyv(crate = ::redbdber::rkyv)]
        });
    }
    if plan.kinds.contains_key(&StorageKind::SerdeJson) {
        prelude.extend(quote! {
            #[derive(::redbdber::serde::Serialize, ::redbdber::serde::Deserialize)]
            #[serde(crate = "::redbdber::serde")]
        });
    }

    // 2. Per-kind impls.
    let mut impls = TokenStream::new();
    for (kind, role) in &plan.kinds {
        match kind {
            StorageKind::Native => impls.extend(native_impl(input)?),
            StorageKind::Rkyv => impls.extend(rkyv_impls(input, *role)),
            StorageKind::SerdeJson => { /* codec is blanket; nothing per-type — see §12 */ }
        }
    }

    Ok(quote! {
        #prelude
        #original
        #impls
    })
}

// ---- native driver -------------------------------------------------------------------------

// One uniform body works for every sized native repr — scalar, String, Vec<u8>, [u8; N] — because
// `NativeCodec::<Repr>::Owned == Repr` and we mirror the repr's *view* (so a String newtype keeps a
// borrowed &str view). The macro only picks the field member. Fail-closed for free: `type Repr = F`
// requires `F: NativePayload`, so a wrapper around a non-native type is a clean compile error.
fn native_impl(input: &Input) -> syn::Result<TokenStream> {
    let (field_ty, member) = input.newtype_field()?;
    let ident = &input.ident;

    Ok(quote! {
        impl ::redbdber::__private::NativeNewtype for #ident {
            type Repr = #field_ty;

            type View<'a>
                = <::redbdber::__private::NativeCodec
                    as ::redbdber::__private::ValueCodec<#field_ty>>::View<'a>
            where
                Self: 'a;

            fn as_repr(&self) -> &Self::Repr {
                &self.#member
            }

            fn view_from_repr<'a>(
                view: <::redbdber::__private::NativeCodec
                    as ::redbdber::__private::ValueCodec<Self::Repr>>::View<'a>,
            ) -> ::core::result::Result<Self::View<'a>, ::redbdber::__private::CodecError>
            where
                Self::Repr: 'a,
                ::redbdber::__private::NativeCodec:
                    ::redbdber::__private::ValueCodec<Self::Repr>,
            {
                ::core::result::Result::Ok(view)
            }

            fn to_owned_from_view(
                view: Self::View<'_>,
            ) -> ::core::result::Result<Self, ::redbdber::__private::CodecError> {
                ::core::result::Result::Ok(Self {
                    #member: <::redbdber::__private::NativeCodec
                        as ::redbdber::__private::ValueCodec<Self::Repr>>::to_owned(view)?,
                })
            }
        }
    })
}

// ---- rkyv driver ---------------------------------------------------------------------------

fn rkyv_impls(input: &Input, role: Role) -> TokenStream {
    let admitted = admitted_impl(input);
    let witness = witness(input);
    let key = match role {
        Role::Value => TokenStream::new(),
        Role::Key => key_impl(input),
    };
    quote! { #admitted #witness #key }
}

fn admitted_impl(input: &Input) -> TokenStream {
    let ident = &input.ident;
    let mut generics = input.generics.clone();
    add_field_bounds(&mut generics, &input.field_types);
    let (impl_generics, type_generics, where_clause) = generics.split_for_impl();
    quote! {
        unsafe impl #impl_generics ::redbdber::__private::RkyvAdmitted for #ident #type_generics
        #where_clause {}
    }
}

fn witness(input: &Input) -> TokenStream {
    if !input.generics.params.is_empty() {
        return TokenStream::new(); // generic: checked at the concrete use site by the codec
    }
    let ident = &input.ident;
    quote! {
        const _: () = ::redbdber::__private::assert_root_align_1::<#ident>();
    }
}

fn key_impl(input: &Input) -> TokenStream {
    let ident = &input.ident;

    if input.generics.params.is_empty() {
        // Concrete key: RkyvKey's supertrait/where bounds are satisfied by concrete facts. No
        // where-clause, and — importantly — no `::rkyv::` path in generated code.
        return quote! {
            impl ::redbdber::__private::RkyvKey for #ident {}
        };
    }

    // Generic key: defer the trait bounds, routed through the facade. (Rare; here for completeness.)
    let (_, type_generics, _) = input.generics.split_for_impl();
    let self_ty: syn::Type = syn::parse_quote!(#ident #type_generics);
    let mut generics = input.generics.clone();
    add_field_bounds(&mut generics, &input.field_types);
    let wc = generics.make_where_clause();
    wc.predicates.push(syn::parse_quote!(#self_ty: ::redbdber::__private::RkyvAdmitted));
    wc.predicates.push(syn::parse_quote!(#self_ty: ::redbdber::rkyv::Archive));
    wc.predicates.push(syn::parse_quote!(#self_ty: ::core::cmp::Ord));
    wc.predicates.push(syn::parse_quote!(
        ::redbdber::rkyv::Archived<#self_ty>: ::redbdber::rkyv::Deserialize<
            #self_ty,
            ::redbdber::rkyv::api::high::HighDeserializer<::redbdber::rkyv::rancor::Error>
        >
    ));
    let (impl_generics, type_generics, where_clause) = generics.split_for_impl();
    quote! {
        impl #impl_generics ::redbdber::__private::RkyvKey for #ident #type_generics
        #where_clause {}
    }
}

fn add_field_bounds(generics: &mut syn::Generics, field_types: &[syn::Type]) {
    if field_types.is_empty() {
        return;
    }
    let wc = generics.make_where_clause();
    for ty in field_types {
        wc.predicates.push(syn::parse_quote!(#ty: ::redbdber::__private::RkyvAdmitted));
    }
}
```

---

## 8. Worked expansions

`#[redbdber(value(encoded))] struct Job { id: JobId, name: String }`:

```rust
#[derive(::redbdber::rkyv::Archive, ::redbdber::rkyv::Serialize, ::redbdber::rkyv::Deserialize)]
#[rkyv(crate = ::redbdber::rkyv)]
struct Job { id: JobId, name: String }

unsafe impl ::redbdber::__private::RkyvAdmitted for Job
where
    JobId: ::redbdber::__private::RkyvAdmitted,
    String: ::redbdber::__private::RkyvAdmitted,
{}
const _: () = ::redbdber::__private::assert_root_align_1::<Job>();
```

`#[redbdber(key(native))] struct JobId(u64)` — no rkyv anything, just the native impl:

```rust
impl ::redbdber::__private::NativeNewtype for JobId {
    type Repr = u64;
    type View<'a> = <::redbdber::__private::NativeCodec
        as ::redbdber::__private::ValueCodec<u64>>::View<'a> where Self: 'a;
    fn as_repr(&self) -> &Self::Repr { &self.0 }
    // view_from_repr / to_owned_from_view as above
}
```

`#[redbdber(key(encoded), value(encoded))] struct Thing(u64)` — dedup to a single rkyv kind
(`Key`), so exactly one admission + one `RkyvKey`, not two of anything.

---

## 9. Coexistence: native and encoded on one type

`#[redbdber(value(native), value(encoded))] struct UserId(u64)` emits the Archive derives, the
`NativeNewtype` impl, and the `RkyvAdmitted` impl + witness — all coexisting (distinct traits, and
`UserId` bare vs `Encoded<UserId, RkyvCodec>` are distinct `LogicalValue` impls). The table picks
which encoding it uses:

```rust
type UsersById   = redbdber::LogicalTable<UserId, redbdber::Rkyv<User>>;         // native key (bare)
type UsersByIdRk = redbdber::LogicalTable<redbdber::Rkyv<UserId>, redbdber::Rkyv<User>>; // rkyv key
```

Native newtypes are used **bare** (`UserId`) because `impl NativeNewtype` chains through
`NativePayload` to `LogicalValue`/`LogicalKey`; the optional `Native<UserId>` identity alias just
documents intent. Encoded types always go through `Rkyv<T>` / `Json<T>`. This preserves the split:
the attribute declares *what encodings a type supports*, the table type chooses *which one it uses*.

A note on native key-eligibility: `key(native)` and `value(native)` emit the identical
`NativeNewtype` impl (native gives both roles from one impl), so the role is informational for native.
Whether the type is actually usable as a key — i.e. whether the repr is a native *key* (`u64` yes,
`f64` no) — is checked when the table type is instantiated (`KeyCodec<UserId>` must resolve), not at
the attribute. That is fail-closed at the use site; document the error location so it isn't
surprising.

---

## 10. The discovery error

Bare `#[redbdber]` / `#[redbdber()]` produces the `DISCOVERY` message from §4, which lists
`native`, `encoded`, and `encoded(serde_json)`. This is the whole reason the category is required:
every first use surfaces `native` as an option, so it cannot be silently missed the way a
rkyv-default would hide it.

---

## 11. Downstream usage

```toml
[dependencies]
redbdber = { version = "0.1.0", features = ["derive"] }
# no direct rkyv or serde dependency required
```

```rust
use redbdber::redbdber; // enables the bare #[redbdber(...)] spelling

#[redbdber(key(native))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct JobId(u64);

#[redbdber(value(encoded))]
#[derive(Debug, Clone, PartialEq, Eq)]
struct Job {
    id: JobId,
    name: String,
}

type JobsById = redbdber::LogicalTable<JobId, redbdber::Rkyv<Job>>;
```

Keys must derive `Ord` (native: the repr must be a native key; rkyv: `RkyvKey` requires `Ord`).

---

## 12. Deferred: the `serde_json` format

`encoded(serde_json)` parses today (§4) but needs the runtime codec, added behind a `serde-json`
feature: a `SerdeJsonCodec` with blanket `ValueCodec`/`KeyCodec` impls (`T: Serialize +
DeserializeOwned`, plus `Ord` for keys via a `SerdeJsonKey` blanket), a `Json<T>` alias, and
`SerdeJsonCodec`/`SerdeJsonKey` in `__private`. The macro side is already handled: the serde-json
kind contributes only the serde derives (§7, already routed through `::redbdber::serde` with
`#[serde(crate = "::redbdber::serde")]`), and no per-type impl. Until the codec lands, `Json<T>` is
unavailable, so `encoded(serde_json)` compiles the derives but has no table type to use — document
this, or temporarily reject `SerdeJson` in `validate` with a "not yet available" error.

Two honest caveats when it lands: JSON is not zero-copy, so `SerdeJsonCodec::view` returns an owned
value and a JSON column allocates on every read (unlike an rkyv column that borrows); and JSON bytes
are not order-preserving, so JSON key comparison must deserialize both sides and compare via `Ord`
(correct, but slower than rkyv key comparison).

---

## 13. Implementation order

1. `lib.rs`: `extern crate self as redbdber;`, the facade re-exports, `#[cfg(feature="derive")] pub
   use redbdber_derive::redbdber;`, `Rkyv<T>`/`Native<T>`, and the expanded `__private`.
2. `rkyv.rs`: delete old helper macros; `RkyvValue` blanket. (Floor/codec unchanged.)
3. Derive crate: `lib.rs` shim, `model.rs` (parse + fold + `newtype_field`), `fields.rs`.
4. `validate.rs`: per-kind rules with the two parse fixes.
5. `expand.rs`: derive union + native driver + rkyv driver.
6. Tests:
   - unit tests in `redbdber-derive`: `syn::parse_str` a `DeriveInput` + a plan, run `validate` +
     `expand`, assert on tokens (possible only because logic lives in `proc_macro2` modules);
     include the dedup case (`key(encoded), value(encoded)` → one admission + one `RkyvKey`) and the
     discovery error.
   - `trybuild` compile-fail fixtures in `redbdber/tests/`: over-aligned field, non-admitted field,
     non-admitted `Vec` element, `#[rkyv(with = ...)]` rejection, recursive graph, generic bad
     instantiation, `native` on a multi-field struct, `native` around a non-native type, and bare
     `#[redbdber]`.
7. `serde-json` codec + feature (§12) once the rkyv + native paths are solid.

---

## 14. What stayed and what changed

Unchanged from the admission guide and the prior revision: the `RkyvAdmitted` self-registration
model, the alignment self-check and floor, the facade + `#[rkyv(crate = ::redbdber::rkyv)]` version
pinning, and the two validator parse-bug fixes. Changed: one `#[redbdber(...)]` attribute replacing
`rkyv_value`/`rkyv_key`; a required storage category (no default codec) so `native` is discoverable;
`encoded` defaulting to `rkyv`; a `Map<StorageKind, Role>` fold with `Key` dominating that dedups
same-kind value+key into one emission; per-kind drivers with a shared derive union; and the
`NativeNewtype` driver for the native path.