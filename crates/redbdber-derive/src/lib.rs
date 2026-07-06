//! `#[derive(RkyvAdmitted)]` — the one thing ordinary code cannot do.
//!
//! The derive reads a struct or enum definition and lists its field and
//! variant payload types, so those types can be *required* to be members of
//! the admitted set. That is its entire job. It never walks nested types,
//! never inspects a container's internals, and never computes an alignment
//! itself — the alignment-max rule, the container admissions, and the
//! membership graph in the runtime crate do the placement work. The derive
//! only supplies the local shape, plus the concrete-type assertions that
//! need to be emitted at the definition site.
//!
//! For a struct it emits three items:
//!
//! 1. `unsafe impl RkyvAdmitted for T where <each field type>: RkyvAdmitted {}`
//!    — the membership edges. Because generics are rejected (see below), every
//!    bound is concrete, and concrete impl where-clauses are checked eagerly
//!    at the definition, under `cargo check`. Each predicate carries the span
//!    of its field, so a violation points at the offending field.
//! 2. `const _: () = assert_root_align_1::<T>();` — the eager root witness.
//! 3. `const _: () = assert_archived_size_sum::<T>(sum of archived field
//!    sizes);` — the no-padding/completeness cross-check (structs only): with
//!    every archived object at alignment 1 there is no padding, so the
//!    archived struct's size must equal the sum of its archived field sizes.
//!    This trips if a serialization override slips through and the inline
//!    layout stops matching the types the bounds describe.
//!
//! Enums get items 1 and 2; the archived tag's shape is covered by the root
//! witness, and the size-sum identity does not hold for enums (tag + max).
//!
//! # Root storage
//!
//! `#[redbdber::Storable]` is the root-value rkyv path. It takes no arguments,
//! prepends rkyv's derives and the rkyv crate path attribute to the item, then
//! emits the same admission items plus the `Storable` implementation.
//!
//! ```text
//! #[redbdber::Storable]
//! #[derive(Debug, PartialEq)]
//! struct ScheduledJob { run_at_ms: u64, payload: String }
//! ```
//!
//! `#[redbdber::NewType]` is the native newtype path. It takes no arguments,
//! accepts exactly one-field structs, and emits a `Storable` implementation
//! that delegates directly to the field type's existing native `Storable`
//! implementation. It does not inject rkyv derives and does not emit admission
//! witnesses.
//!
//! ```text
//! #[redbdber::NewType]
//! struct UserId(u64);
//! ```
//!
//! Keys are intentionally not accepted here; they should be added as a
//! separate macro.
//!
//! # Rejections (from the admission design's concrete-shape policy)
//!
//! - **Lifetime parameters** on any redbdber payload, and **type/const
//!   parameters** on either storage path for now: stored types must be single
//!   concrete shapes. The rkyv path needs that because the archived layout is
//!   part of the on-disk format; the native path currently requires a concrete
//!   one-field wrapper around an existing storable representation.
//! - **Custom rkyv attributes** anywhere on the payload item, enum variants,
//!   or fields: rkyv attributes can change the subject, graph, field layout,
//!   bounds, names, or archived shape in ways the local admission proof does
//!   not model. `#[redbdber::Storable]` injects the one rkyv attribute this
//!   crate needs: `#[rkyv(crate = ...)]`.
//! - **Visible alignment overrides** (`#[repr(align(N))]`): an alignment
//!   override on the source type cannot be relied upon to reach the
//!   serialized layout the proof checks.
//!
//! Paths are emitted against `::redbdber`; if the runtime crate is renamed,
//! the path constants below are the only thing to update.

use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;
use quote::{quote, quote_spanned};
use syn::{Data, DeriveInput, Error, Fields, Type, parse_macro_input, spanned::Spanned};

#[proc_macro_attribute]
#[allow(non_snake_case)]
pub fn Storable(args: TokenStream, item: TokenStream) -> TokenStream {
    if !args.is_empty() {
        return Error::new(
            proc_macro2::Span::call_site(),
            "`#[redbdber::Storable]` takes no arguments",
        )
        .into_compile_error()
        .into();
    }

    let input = parse_macro_input!(item as DeriveInput);
    expand_storable_attribute(&input)
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

#[proc_macro_attribute]
#[allow(non_snake_case)]
pub fn NewType(args: TokenStream, item: TokenStream) -> TokenStream {
    if !args.is_empty() {
        return Error::new(
            proc_macro2::Span::call_site(),
            "`#[redbdber::NewType]` takes no arguments",
        )
        .into_compile_error()
        .into();
    }

    let input = parse_macro_input!(item as DeriveInput);
    expand_newtype_attribute(&input)
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

#[proc_macro_derive(RkyvAdmitted, attributes(rkyv))]
pub fn derive_rkyv_admitted(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    expand_rkyv_admitted(&input)
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

fn expand_storable_attribute(input: &DeriveInput) -> Result<TokenStream2, Error> {
    validate_admitted_shape(input)?;

    let item = input;
    let derive_rkyv = derive_rkyv_path();
    let storable = expand_storable_items(input)?;

    Ok(quote! {
        #[derive(#derive_rkyv::Archive, #derive_rkyv::Serialize, #derive_rkyv::Deserialize)]
        #[rkyv(crate = #derive_rkyv)]
        #item

        #storable
    })
}

fn expand_rkyv_admitted(input: &DeriveInput) -> Result<TokenStream2, Error> {
    validate_admitted_shape(input)?;
    expand_admission_items(input)
}

fn expand_newtype_attribute(input: &DeriveInput) -> Result<TokenStream2, Error> {
    validate_newtype_shape(input)?;

    let item = input;
    let storable = expand_newtype_impl(input)?;

    Ok(quote! {
        #item

        #storable
    })
}

fn expand_admission_items(input: &DeriveInput) -> Result<TokenStream2, Error> {
    let member_types = collect_member_types(input)?;
    let name = &input.ident;

    let bounds = member_types.iter().map(|ty| {
        quote_spanned! {ty.span()=>
            #ty: ::redbdber::logical::RkyvAdmitted
        }
    });

    let witness = quote! {
        const _: () = ::redbdber::logical::assert_root_align_1::<#name>();
    };

    let size_sum = if matches!(input.data, Data::Struct(_)) {
        let sizes = member_types.iter().map(|ty| {
            quote_spanned! {ty.span()=>
                ::core::mem::size_of::<
                    <#ty as ::redbdber::__private::rkyv::Archive>::Archived,
                >()
            }
        });
        quote! {
            const _: () = ::redbdber::logical::assert_archived_size_sum::<#name>(
                0 #( + #sizes )*
            );
        }
    } else {
        TokenStream2::new()
    };

    Ok(quote! {
        unsafe impl ::redbdber::logical::RkyvAdmitted for #name
        where
            #( #bounds, )*
        {
        }

        #witness

        #size_sum
    })
}

fn validate_admitted_shape(input: &DeriveInput) -> Result<(), Error> {
    validate_common_shape(input)?;
    reject_rkyv_type_generics(input)?;
    reject_rkyv_const_generics(input)?;
    reject_alignment_overrides(input)?;
    Ok(())
}

fn validate_newtype_shape(input: &DeriveInput) -> Result<(), Error> {
    validate_common_shape(input)?;
    reject_native_type_generics(input)?;
    reject_native_const_generics(input)?;
    collect_newtype_field(input)?;
    Ok(())
}

fn validate_common_shape(input: &DeriveInput) -> Result<(), Error> {
    reject_unions(input)?;
    reject_lifetimes(input)?;
    reject_custom_rkyv_attrs(input)?;
    Ok(())
}

fn reject_unions(input: &DeriveInput) -> Result<(), Error> {
    if matches!(input.data, Data::Union(_)) {
        return Err(Error::new_spanned(
            &input.ident,
            "redbdber does not support unions",
        ));
    }

    Ok(())
}

fn reject_lifetimes(input: &DeriveInput) -> Result<(), Error> {
    if let Some(lifetime) = input.generics.lifetimes().next() {
        return Err(Error::new_spanned(
            lifetime,
            "redbdber payloads with lifetime parameters are not supported",
        ));
    }

    Ok(())
}

fn reject_rkyv_type_generics(input: &DeriveInput) -> Result<(), Error> {
    if let Some(param) = input.generics.type_params().next() {
        return Err(Error::new_spanned(
            param,
            "rkyv payloads cannot be generic: a stored type's archived layout is part of the \
             on-disk format, so a type parameter would make that layout, including its \
             alignment, depend on the instantiation. Use a concrete type per stored shape.",
        ));
    }

    Ok(())
}

fn reject_rkyv_const_generics(input: &DeriveInput) -> Result<(), Error> {
    if let Some(param) = input.generics.const_params().next() {
        return Err(Error::new_spanned(
            param,
            "rkyv payloads cannot be const-generic: the archived layout is part of the \
             on-disk format. Use a concrete type per stored shape.",
        ));
    }

    Ok(())
}

fn reject_native_type_generics(input: &DeriveInput) -> Result<(), Error> {
    if let Some(param) = input.generics.type_params().next() {
        return Err(Error::new_spanned(
            param,
            "native storage does not support generic type parameters",
        ));
    }

    Ok(())
}

fn reject_native_const_generics(input: &DeriveInput) -> Result<(), Error> {
    if let Some(param) = input.generics.const_params().next() {
        return Err(Error::new_spanned(
            param,
            "native storage does not support const generic parameters",
        ));
    }

    Ok(())
}

/// Visible alignment overrides break the link between the source type and
/// the serialized layout the witness checks.
fn reject_alignment_overrides(input: &DeriveInput) -> Result<(), Error> {
    for attr in &input.attrs {
        if !attr.path().is_ident("repr") {
            continue;
        }

        attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("align") {
                return Err(
                    meta.error("#[repr(align(...))] is not supported on redbdber rkyv payloads")
                );
            }

            if meta.input.peek(syn::token::Paren) {
                let content;
                syn::parenthesized!(content in meta.input);
                let _: TokenStream2 = content.parse()?;
            }

            Ok(())
        })?;
    }

    Ok(())
}

fn reject_custom_rkyv_attrs(input: &DeriveInput) -> Result<(), Error> {
    reject_rkyv_attrs(&input.attrs)?;

    match &input.data {
        Data::Struct(data) => reject_field_rkyv_attrs(&data.fields)?,
        Data::Enum(data) => {
            for variant in &data.variants {
                reject_rkyv_attrs(&variant.attrs)?;
                reject_field_rkyv_attrs(&variant.fields)?;
            }
        }
        Data::Union(_) => {}
    }

    Ok(())
}

fn reject_field_rkyv_attrs(fields: &Fields) -> Result<(), Error> {
    for field in fields {
        reject_rkyv_attrs(&field.attrs)?;
    }
    Ok(())
}

fn reject_rkyv_attrs(attrs: &[syn::Attribute]) -> Result<(), Error> {
    for attr in attrs {
        if attr.path().is_ident("rkyv") {
            return Err(Error::new_spanned(
                attr,
                "custom `#[rkyv(...)]` attributes are not supported on redbdber payloads",
            ));
        }
    }
    Ok(())
}

/// Every field type of a struct, or every variant payload type of an enum.
fn collect_member_types(input: &DeriveInput) -> Result<Vec<Type>, Error> {
    let mut types = Vec::new();

    let mut push_fields = |fields: &Fields| {
        for field in fields {
            types.push(field.ty.clone());
        }
    };

    match &input.data {
        Data::Struct(data) => push_fields(&data.fields),
        Data::Enum(data) => {
            for variant in &data.variants {
                push_fields(&variant.fields);
            }
        }
        Data::Union(_) => {
            return Err(Error::new(
                input.ident.span(),
                "`RkyvAdmitted` cannot be derived for unions",
            ));
        }
    }

    Ok(types)
}

fn collect_newtype_field(input: &DeriveInput) -> Result<(Type, syn::Member, TokenStream2), Error> {
    let data = match &input.data {
        Data::Struct(data) => data,
        Data::Enum(_) => {
            return Err(Error::new_spanned(
                &input.ident,
                "`#[redbdber::NewType]` requires a single-field struct; enums are not supported",
            ));
        }
        Data::Union(_) => {
            return Err(Error::new_spanned(
                &input.ident,
                "`#[redbdber::NewType]` does not support unions",
            ));
        }
    };

    let mut fields = data.fields.iter().enumerate();
    let (index, field) = fields.next().ok_or_else(|| {
        Error::new_spanned(
            &input.ident,
            "`#[redbdber::NewType]` requires exactly one field; this type has none",
        )
    })?;

    if fields.next().is_some() {
        return Err(Error::new_spanned(
            &input.ident,
            "`#[redbdber::NewType]` requires exactly one field; this type has more than one",
        ));
    }

    let member = match &field.ident {
        Some(name) => syn::Member::Named(name.clone()),
        None => syn::Member::Unnamed(syn::Index {
            index: index as u32,
            span: field.span(),
        }),
    };

    let construct = match &field.ident {
        Some(name) => quote!(Self { #name: field }),
        None => quote!(Self(field)),
    };

    Ok((field.ty.clone(), member, construct))
}

fn expand_storable_items(input: &DeriveInput) -> Result<TokenStream2, Error> {
    let admission = expand_admission_items(input)?;
    let storable = expand_storable_impl(input);

    Ok(quote! {
        #admission

        #storable
    })
}

fn expand_newtype_impl(input: &DeriveInput) -> Result<TokenStream2, Error> {
    let name = &input.ident;
    let (repr, member, construct) = collect_newtype_field(input)?;

    Ok(quote! {
        impl ::redbdber::logical::Storable for #name
        where
            #repr: ::redbdber::logical::Storable<Input = #repr, Owned = #repr>,
        {
            type Input = #name;
            type Owned = #name;
            type View<'a> = <#repr as ::redbdber::logical::Storable>::View<'a>;
            type Bytes<'a> = <#repr as ::redbdber::logical::Storable>::Bytes<'a>;

            fn fixed_width() -> ::core::option::Option<usize> {
                <#repr as ::redbdber::logical::Storable>::fixed_width()
            }

            fn bytes(
                value: &Self::Input,
            ) -> ::core::result::Result<Self::Bytes<'_>, ::redbdber::logical::CodecError> {
                <#repr as ::redbdber::logical::Storable>::bytes(&value.#member)
            }

            fn view(
                bytes: &[u8],
            ) -> ::core::result::Result<Self::View<'_>, ::redbdber::logical::CodecError> {
                <#repr as ::redbdber::logical::Storable>::view(bytes)
            }

            fn to_owned(
                view: Self::View<'_>,
            ) -> ::core::result::Result<Self::Owned, ::redbdber::logical::CodecError> {
                let field = <#repr as ::redbdber::logical::Storable>::to_owned(view)?;
                ::core::result::Result::Ok(#construct)
            }
        }
    })
}

fn expand_storable_impl(input: &DeriveInput) -> TokenStream2 {
    let name = &input.ident;
    let rkyv = rkyv_path();

    quote! {
        impl ::redbdber::logical::Storable for #name {
            type Input = #name;
            type Owned = #name;
            type View<'a> = &'a <#name as #rkyv::Archive>::Archived;
            type Bytes<'a> = #rkyv::util::AlignedVec;

            fn bytes(
                value: &Self::Input,
            ) -> ::core::result::Result<Self::Bytes<'_>, ::redbdber::logical::CodecError> {
                const { ::redbdber::logical::assert_admitted::<#name>() };

                #rkyv::to_bytes::<#rkyv::rancor::Error>(value).map_err(|error| {
                    ::redbdber::logical::CodecError::new(
                        ::redbdber::logical::CodecPhase::Bytes,
                        ::std::string::ToString::to_string(&error),
                    )
                })
            }

            fn view(
                bytes: &[u8],
            ) -> ::core::result::Result<Self::View<'_>, ::redbdber::logical::CodecError> {
                const { ::redbdber::logical::assert_admitted::<#name>() };

                #rkyv::access::<<#name as #rkyv::Archive>::Archived, #rkyv::rancor::Error>(bytes)
                    .map_err(|error| {
                        ::redbdber::logical::CodecError::new(
                            ::redbdber::logical::CodecPhase::View,
                            ::std::string::ToString::to_string(&error),
                        )
                    })
            }

            fn to_owned(
                view: Self::View<'_>,
            ) -> ::core::result::Result<Self::Owned, ::redbdber::logical::CodecError> {
                #rkyv::deserialize::<#name, #rkyv::rancor::Error>(view).map_err(|error| {
                    ::redbdber::logical::CodecError::new(
                        ::redbdber::logical::CodecPhase::ToOwned,
                        ::std::string::ToString::to_string(&error),
                    )
                })
            }
        }
    }
}

fn derive_rkyv_path() -> TokenStream2 {
    quote!(::redbdber::rkyv)
}

fn rkyv_path() -> TokenStream2 {
    quote!(::redbdber::__private::rkyv)
}
