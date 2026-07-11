//! redbdber-derive - storage and key derivation macros
//! ====================================================
//!
//! Two attribute macros put a user type onto redb through the logical layer,
//! plus a bare admission derive for nested types that are never stored on
//! their own.
//!
//! The macros never emit an impl for any type other than the annotated one.
//! A parent that contains `Child` only ever *requires* `Child`'s membership
//! (through the schema references and the `STRUCTURE_CHECK` calls it emits for
//! itself); it never provides `Child`'s impls. `Child` supplies those once, at
//! its own definition. So any number of parents may nest the same child with
//! no colliding impls, and Rust's coherence enforces the single-impl rule
//! rather than macro discipline. The one invariant the whole property rests on:
//! every emitted item is keyed to `Self`, never to a field type.
//!
//! # `#[redbdber::value]`
//!
//! With no argument, this is the rkyv value path. It prepends rkyv's derives and
//! crate-path attribute to the item, then emits admission and `Storable` items.
//! Structs, tuple structs, and enums are accepted.
//!
//! ```text
//! #[redbdber::value]
//! #[derive(Debug, PartialEq)]
//! struct ScheduledJob { run_at_ms: u64, payload: String }
//! ```
//!
//! `#[redbdber::value(newtype)]` accepts exactly one-field structs. It injects
//! no rkyv derives and delegates root storage to the field's existing
//! `Storable` implementation. The wrapper reuses the inner bytes and borrowed
//! view while receiving its own nominal `StorageSchema::Newtype` identity.
//!
//! ```text
//! #[redbdber::value(newtype)]
//! struct StoredCustomer(CustomerRecord);
//! ```
//!
//! The wrapped type must be an owned root:
//! `Storable<Input = Inner, Owned = Inner>`. Newtype mode is root-only; it does
//! not make the wrapper admitted or orderable in archived field position.
//!
//! # `#[redbdber::key]`
//!
//! With no argument, a key is the rkyv value expansion plus the ordering trio
//! (`Orderable`, `ArchivedOrd`, `KeyOrd`). Struct keys compare fields
//! lexicographically in declaration order. Enum keys compare declaration-order
//! variant index first, then the matching payload lexicographically. Schema and
//! comparison come from the same walk, so they cannot drift apart.
//!
//! ```text
//! #[redbdber::key]
//! #[derive(Debug, PartialEq)]
//! struct SortKey { shard: u64, id: u64 }
//! ```
//!
//! `#[redbdber::key(newtype)]` delegates the same root storage as value-newtype
//! mode and delegates root comparison plus `ORDER_SCHEMA` to the wrapped key.
//! It therefore accepts any owned root implementing `KeyOrd`, not only native
//! scalar types.
//!
//! ```text
//! #[redbdber::key(newtype)]
//! struct UserId(u64);
//! ```
//!
//! Each structural comparison call is guarded by a
//! `where <field type>: ArchivedOrd` predicate carrying the field's span, so a
//! field whose type does not order fails at the field rather than deep inside a
//! generated method body.
//!
//! # `#[derive(RkyvAdmitted)]`
//!
//! Admission only, for a nested type that appears inside stored types but is
//! never a root itself. Emits the same admission items as `value`'s storage
//! half - the storage schema, the reachable-member check, and the eager
//! witnesses - without a `Storable` impl and without injecting rkyv's derives
//! (the type is expected to derive `Archive`/`Serialize`/`Deserialize`
//! alongside).
//!
//! # Admission items (shared)
//!
//! For every admitted type the crate emits:
//!
//! - `unsafe impl RkyvAdmitted for T` carrying `SCHEMA` (the persistent storage
//!   identity, built from each member's own `SCHEMA`) and `STRUCTURE_CHECK`
//!   (one `assert_admitted::<member>()` per field/variant-payload type, each
//!   spanned to its field, which is the membership recursion).
//! - `const _: () = assert_admitted::<T>();` - the eager root witness. It runs
//!   the alignment-1 check on the archived root and evaluates the structure
//!   check, at the definition, under `cargo check`.
//! - structs only: `const _: () = assert_archived_size_sum::<T>(sum of archived
//!   field sizes)` - with every archived object at alignment 1 there is no
//!   padding, so the archived struct's size must equal the sum of its archived
//!   field sizes. This trips if a serialization override changes the inline
//!   layout out from under the declared fields. The identity does not hold for
//!   enums (tag plus max), so enums get only the root witness.
//!
//! # Rejections (concrete-shape policy)
//!
//! - Lifetime parameters, and type/const parameters in either regular or
//!   newtype mode: every stored specification must have one concrete shape.
//! - On the rkyv-backed path, custom `#[rkyv(...)]` attributes anywhere on the
//!   item, its variants, or its fields: they can change the archived subject,
//!   graph, layout, or bounds in ways the local admission proof does not model.
//!   The macro injects the one attribute it needs, `#[rkyv(crate = ...)]`.
//! - On the rkyv-backed path, visible alignment overrides
//!   (`#[repr(align(N))]`): an override on the source type is not guaranteed to
//!   reach the serialized layout the witness checks.
//!
//! Paths are emitted against `::redbdber`; if the runtime crate is renamed, the
//! path helpers at the bottom are the only thing to update.

use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;
use quote::{quote, quote_spanned};
use syn::{Data, DeriveInput, Error, Fields, Type, parse_macro_input, spanned::Spanned};

#[proc_macro_attribute]
pub fn value(args: TokenStream, item: TokenStream) -> TokenStream {
    let newtype = if args.is_empty() {
        false
    } else {
        let argument = match syn::parse::<syn::Ident>(args) {
            Ok(argument) => argument,
            Err(_) => {
                return Error::new(
                    proc_macro2::Span::call_site(),
                    "`#[redbdber::value]` accepts no argument or the single argument `newtype`",
                )
                .into_compile_error()
                .into();
            }
        };

        if argument.to_string() != "newtype" {
            return Error::new_spanned(
                argument,
                "`#[redbdber::value]` accepts no argument or the single argument `newtype`",
            )
            .into_compile_error()
            .into();
        }

        true
    };

    let input = parse_macro_input!(item as DeriveInput);
    let expansion = if newtype {
        expand_newtype_value(&input)
    } else {
        expand_value(&input)
    };

    expansion.unwrap_or_else(Error::into_compile_error).into()
}

#[proc_macro_attribute]
pub fn key(args: TokenStream, item: TokenStream) -> TokenStream {
    let newtype = if args.is_empty() {
        false
    } else {
        let argument = match syn::parse::<syn::Ident>(args) {
            Ok(argument) => argument,
            Err(_) => {
                return Error::new(
                    proc_macro2::Span::call_site(),
                    "`#[redbdber::key]` accepts no argument or the single argument `newtype`",
                )
                .into_compile_error()
                .into();
            }
        };

        if argument.to_string() != "newtype" {
            return Error::new_spanned(
                argument,
                "`#[redbdber::key]` accepts no argument or the single argument `newtype`",
            )
            .into_compile_error()
            .into();
        }

        true
    };

    let input = parse_macro_input!(item as DeriveInput);
    let expansion = if newtype {
        expand_newtype_key(&input)
    } else {
        expand_key(&input)
    };

    expansion.unwrap_or_else(Error::into_compile_error).into()
}

#[proc_macro_derive(RkyvAdmitted, attributes(rkyv))]
pub fn derive_rkyv_admitted(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    expand_rkyv_admitted(&input)
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

// ------------------------------------------------------------------------- //
// Top-level expansions
// ------------------------------------------------------------------------- //

fn expand_value(input: &DeriveInput) -> Result<TokenStream2, Error> {
    validate_admitted_shape(input)?;

    let item = input;
    let derive_rkyv = derive_rkyv_path();
    let admission = expand_admission_items(input)?;
    let storable = expand_storable_impl(input);

    Ok(quote! {
        #[derive(#derive_rkyv::Archive, #derive_rkyv::Serialize, #derive_rkyv::Deserialize)]
        #[rkyv(crate = #derive_rkyv)]
        #item

        #admission

        #storable
    })
}

fn expand_key(input: &DeriveInput) -> Result<TokenStream2, Error> {
    let value = expand_value(input)?;
    let ordering = expand_ordering_impls(input)?;

    Ok(quote! {
        #value

        #ordering
    })
}

fn expand_newtype_value(input: &DeriveInput) -> Result<TokenStream2, Error> {
    validate_newtype_shape(input)?;

    let item = input;
    let storable = expand_newtype_storable_impl(input)?;

    Ok(quote! {
        #item

        #storable
    })
}

fn expand_newtype_key(input: &DeriveInput) -> Result<TokenStream2, Error> {
    let value = expand_newtype_value(input)?;
    let ordering = expand_newtype_ordering_impls(input)?;

    Ok(quote! {
        #value

        #ordering
    })
}

fn expand_rkyv_admitted(input: &DeriveInput) -> Result<TokenStream2, Error> {
    validate_admitted_shape(input)?;
    expand_admission_items(input)
}

// ------------------------------------------------------------------------- //
// Admission items: SCHEMA + STRUCTURE_CHECK + eager witnesses
// ------------------------------------------------------------------------- //

fn expand_admission_items(input: &DeriveInput) -> Result<TokenStream2, Error> {
    let name = &input.ident;
    let schema = storage_schema_tokens(&input.data)?;
    let member_types = collect_member_types(input)?;
    let structure_check = structure_check_tokens(&member_types);
    let rkyv = rkyv_path();

    let size_sum = if matches!(input.data, Data::Struct(_)) {
        let sizes = member_types.iter().map(|ty| {
            quote_spanned! {ty.span()=>
                ::core::mem::size_of::<<#ty as #rkyv::Archive>::Archived>()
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
        unsafe impl ::redbdber::logical::RkyvAdmitted for #name {
            const SCHEMA: &'static ::redbdber::logical::StorageSchema = #schema;

            const STRUCTURE_CHECK: () = #structure_check;
        }

        const _: () = ::redbdber::logical::assert_admitted::<#name>();

        #size_sum
    })
}

/// One `assert_admitted::<member>()` per field/variant-payload type. Each call
/// carries the member's span, so a member that is not admitted points at the
/// field rather than at the generated block.
fn structure_check_tokens(member_types: &[Type]) -> TokenStream2 {
    let checks = member_types.iter().map(|ty| {
        quote_spanned! {ty.span()=>
            ::redbdber::logical::assert_admitted::<#ty>();
        }
    });

    quote! {
        {
            #( #checks )*
        }
    }
}

// ------------------------------------------------------------------------- //
// Storage schema construction
// ------------------------------------------------------------------------- //

fn storage_schema_tokens(data: &Data) -> Result<TokenStream2, Error> {
    match data {
        Data::Struct(data) => Ok(struct_storage_schema(&data.fields)),
        Data::Enum(data) => {
            let variants = data.variants.iter().map(|variant| {
                let name = variant.ident.to_string();
                let payload = variant_storage_schema(&variant.fields);
                quote! {
                    ::redbdber::logical::StorageVariant { name: #name, schema: #payload }
                }
            });

            Ok(quote! {
                &::redbdber::logical::StorageSchema::Variants(&[ #( #variants ),* ])
            })
        }
        Data::Union(_) => Err(Error::new(
            union_span(data),
            "redbdber does not support unions",
        )),
    }
}

/// Named and unit declarations map to `Fields`; unnamed declarations map to
/// `Tuple` even when they contain no elements. Consequently, `struct S;` and
/// `struct S {}` render as `<>`, while `struct S()` renders as `()`.
fn struct_storage_schema(fields: &Fields) -> TokenStream2 {
    match fields {
        Fields::Named(named) => {
            let entries = named.named.iter().map(|field| {
                let name = field
                    .ident
                    .as_ref()
                    .expect("named field has an ident")
                    .to_string();
                let ty = &field.ty;
                quote! {
                    ::redbdber::logical::StorageField {
                        name: #name,
                        schema: <#ty as ::redbdber::logical::RkyvAdmitted>::SCHEMA,
                    }
                }
            });
            quote! {
                &::redbdber::logical::StorageSchema::Fields(&[ #( #entries ),* ])
            }
        }
        Fields::Unnamed(unnamed) => {
            let entries = unnamed.unnamed.iter().map(|field| {
                let ty = &field.ty;
                quote! {
                    <#ty as ::redbdber::logical::RkyvAdmitted>::SCHEMA
                }
            });
            quote! {
                &::redbdber::logical::StorageSchema::Tuple(&[ #( #entries ),* ])
            }
        }
        Fields::Unit => quote! {
            &::redbdber::logical::StorageSchema::Fields(&[])
        },
    }
}

/// A unit variant renders as `Leaf("unit")`; named variants map to `Fields`
/// and unnamed variants map to `Tuple`, including an empty `A()` payload.
fn variant_storage_schema(fields: &Fields) -> TokenStream2 {
    match fields {
        Fields::Unit => quote! {
            &::redbdber::logical::StorageSchema::Leaf("unit")
        },
        _ => struct_storage_schema(fields),
    }
}

// ------------------------------------------------------------------------- //
// Storable implementation (rkyv value root)
// ------------------------------------------------------------------------- //

fn expand_storable_impl(input: &DeriveInput) -> TokenStream2 {
    let name = &input.ident;
    let rkyv = rkyv_path();

    quote! {
        impl ::redbdber::logical::Storable for #name {
            const STORAGE_SCHEMA: &'static ::redbdber::logical::StorageSchema =
                <#name as ::redbdber::logical::RkyvAdmitted>::SCHEMA;

            type Input = #name;
            type Owned = #name;
            type View<'a> = &'a <#name as #rkyv::Archive>::Archived;
            type Bytes<'a> = #rkyv::util::AlignedVec;

            fn bytes(
                value: &Self::Input,
            ) -> ::core::result::Result<Self::Bytes<'_>, ::redbdber::logical::CodecErr> {
                const { ::redbdber::logical::assert_admitted::<#name>() };

                #rkyv::to_bytes::<#rkyv::rancor::Error>(value).map_err(|error| {
                    ::redbdber::logical::CodecErr::new(
                        ::redbdber::logical::CodecPhase::Bytes,
                        ::std::string::ToString::to_string(&error),
                    )
                })
            }

            fn view(
                bytes: &[u8],
            ) -> ::core::result::Result<Self::View<'_>, ::redbdber::logical::CodecErr> {
                const { ::redbdber::logical::assert_admitted::<#name>() };

                #rkyv::access::<<#name as #rkyv::Archive>::Archived, #rkyv::rancor::Error>(bytes)
                    .map_err(|error| {
                        ::redbdber::logical::CodecErr::new(
                            ::redbdber::logical::CodecPhase::View,
                            ::std::string::ToString::to_string(&error),
                        )
                    })
            }

            fn to_owned(
                view: Self::View<'_>,
            ) -> ::core::result::Result<Self::Owned, ::redbdber::logical::CodecErr> {
                #rkyv::deserialize::<#name, #rkyv::rancor::Error>(view).map_err(|error| {
                    ::redbdber::logical::CodecErr::new(
                        ::redbdber::logical::CodecPhase::ToOwned,
                        ::std::string::ToString::to_string(&error),
                    )
                })
            }
        }
    }
}

// ------------------------------------------------------------------------- //
// Newtype implementations (delegated root storage and ordering)
// ------------------------------------------------------------------------- //

fn expand_newtype_storable_impl(input: &DeriveInput) -> Result<TokenStream2, Error> {
    let name = &input.ident;
    let storage_name = name.to_string();
    let (inner, member, construct) = collect_newtype_field(input)?;

    Ok(quote! {
        impl ::redbdber::logical::Storable for #name
        where
            #inner: ::redbdber::logical::Storable<Input = #inner, Owned = #inner>,
        {
            const STORAGE_SCHEMA: &'static ::redbdber::logical::StorageSchema =
                &::redbdber::logical::StorageSchema::Newtype(
                    #storage_name,
                    <#inner as ::redbdber::logical::Storable>::STORAGE_SCHEMA,
                );

            type Input = #name;
            type Owned = #name;
            type View<'a> = <#inner as ::redbdber::logical::Storable>::View<'a>;
            type Bytes<'a> = <#inner as ::redbdber::logical::Storable>::Bytes<'a>;

            fn fixed_width() -> ::core::option::Option<usize> {
                <#inner as ::redbdber::logical::Storable>::fixed_width()
            }

            fn bytes(
                value: &Self::Input,
            ) -> ::core::result::Result<Self::Bytes<'_>, ::redbdber::logical::CodecErr> {
                <#inner as ::redbdber::logical::Storable>::bytes(&value.#member)
            }

            fn view(
                bytes: &[u8],
            ) -> ::core::result::Result<Self::View<'_>, ::redbdber::logical::CodecErr> {
                <#inner as ::redbdber::logical::Storable>::view(bytes)
            }

            fn to_owned(
                view: Self::View<'_>,
            ) -> ::core::result::Result<Self::Owned, ::redbdber::logical::CodecErr> {
                let field = <#inner as ::redbdber::logical::Storable>::to_owned(view)?;
                ::core::result::Result::Ok(#construct)
            }
        }
    })
}

fn expand_newtype_ordering_impls(input: &DeriveInput) -> Result<TokenStream2, Error> {
    let name = &input.ident;
    let (inner, _, _) = collect_newtype_field(input)?;

    Ok(quote! {
        impl ::redbdber::logical::Orderable for #name
        where
            #inner: ::redbdber::logical::Orderable,
        {
            const ORDER_SCHEMA: &'static ::redbdber::logical::OrderSchema =
                <#inner as ::redbdber::logical::Orderable>::ORDER_SCHEMA;
        }

        impl ::redbdber::logical::KeyOrd for #name
        where
            #inner: ::redbdber::logical::KeyOrd
                + ::redbdber::logical::Storable<Input = #inner, Owned = #inner>,
        {
            fn cmp_view(
                a: &Self::View<'_>,
                b: &Self::View<'_>,
            ) -> ::core::cmp::Ordering {
                <#inner as ::redbdber::logical::KeyOrd>::cmp_view(a, b)
            }
        }
    })
}

fn collect_newtype_field(input: &DeriveInput) -> Result<(Type, syn::Member, TokenStream2), Error> {
    let data = match &input.data {
        Data::Struct(data) => data,
        Data::Enum(_) => {
            return Err(Error::new_spanned(
                &input.ident,
                "`newtype` mode requires a single-field struct; enums are not supported",
            ));
        }
        Data::Union(_) => {
            return Err(Error::new_spanned(
                &input.ident,
                "redbdber newtype mode does not support unions",
            ));
        }
    };

    let mut fields = data.fields.iter().enumerate();
    let (index, field) = fields.next().ok_or_else(|| {
        Error::new_spanned(
            &input.ident,
            "`newtype` mode requires exactly one field; this type has none",
        )
    })?;

    if fields.next().is_some() {
        return Err(Error::new_spanned(
            &input.ident,
            "`newtype` mode requires exactly one field; this type has more than one",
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

// ------------------------------------------------------------------------- //
// Ordering implementations (key only; structs, tuple structs, and enums)
// ------------------------------------------------------------------------- //

fn expand_ordering_impls(input: &DeriveInput) -> Result<TokenStream2, Error> {
    let name = &input.ident;
    let rkyv = rkyv_path();

    let (order_schema, cmp_bounds, cmp_body) = match &input.data {
        Data::Struct(data) => {
            let members = field_members(&data.fields);
            let order_schema = struct_order_schema(&data.fields);

            let cmp_bounds = members
                .iter()
                .map(|(_, ty)| {
                    quote_spanned! {ty.span()=>
                        #ty: ::redbdber::logical::ArchivedOrd
                    }
                })
                .collect::<Vec<_>>();

            let cmp_chain = members.iter().map(|(member, ty)| {
                quote! {
                    .then_with(|| {
                        <#ty as ::redbdber::logical::ArchivedOrd>::cmp_archived_field(
                            &a.#member,
                            &b.#member,
                        )
                    })
                }
            });

            (
                order_schema,
                cmp_bounds,
                quote! {
                    ::core::cmp::Ordering::Equal #( #cmp_chain )*
                },
            )
        }
        Data::Enum(data) => {
            let variants = data.variants.iter().map(|variant| {
                let variant_name = variant.ident.to_string();
                let payload = match &variant.fields {
                    Fields::Unit => quote! {
                        &::redbdber::logical::OrderSchema::Leaf("unit")
                    },
                    fields => struct_order_schema(fields),
                };

                quote! {
                    ::redbdber::logical::OrderVariant {
                        name: #variant_name,
                        schema: #payload,
                    }
                }
            });

            let order_schema = quote! {
                &::redbdber::logical::OrderSchema::Variants(&[ #( #variants ),* ])
            };

            let cmp_bounds = data
                .variants
                .iter()
                .flat_map(|variant| variant.fields.iter())
                .map(|field| {
                    let ty = &field.ty;
                    quote_spanned! {ty.span()=>
                        #ty: ::redbdber::logical::ArchivedOrd
                    }
                })
                .collect::<Vec<_>>();

            let tag_arms = data.variants.iter().enumerate().map(|(index, variant)| {
                let variant_name = &variant.ident;
                let pattern = match &variant.fields {
                    Fields::Unit => quote! {
                        __RedbdberArchived::#variant_name
                    },
                    Fields::Unnamed(_) => quote! {
                        __RedbdberArchived::#variant_name(..)
                    },
                    Fields::Named(_) => quote! {
                        __RedbdberArchived::#variant_name { .. }
                    },
                };

                quote! {
                    #pattern => #index,
                }
            });

            let payload_arms = data.variants.iter().map(|variant| {
                let variant_name = &variant.ident;

                match &variant.fields {
                    Fields::Unit => quote! {
                        (
                            __RedbdberArchived::#variant_name,
                            __RedbdberArchived::#variant_name,
                        ) => ::core::cmp::Ordering::Equal,
                    },
                    Fields::Unnamed(fields) => {
                        let left = (0..fields.unnamed.len())
                            .map(|index| quote::format_ident!("__redbdber_left_{index}"))
                            .collect::<Vec<_>>();
                        let right = (0..fields.unnamed.len())
                            .map(|index| quote::format_ident!("__redbdber_right_{index}"))
                            .collect::<Vec<_>>();
                        let comparisons = fields
                            .unnamed
                            .iter()
                            .zip(left.iter().zip(right.iter()))
                            .map(|(field, (left, right))| {
                                let ty = &field.ty;
                                quote! {
                                    .then_with(|| {
                                        <#ty as ::redbdber::logical::ArchivedOrd>::cmp_archived_field(
                                            #left,
                                            #right,
                                        )
                                    })
                                }
                            });

                        quote! {
                            (
                                __RedbdberArchived::#variant_name( #( #left ),* ),
                                __RedbdberArchived::#variant_name( #( #right ),* ),
                            ) => {
                                ::core::cmp::Ordering::Equal #( #comparisons )*
                            },
                        }
                    }
                    Fields::Named(fields) => {
                        let left = (0..fields.named.len())
                            .map(|index| quote::format_ident!("__redbdber_left_{index}"))
                            .collect::<Vec<_>>();
                        let right = (0..fields.named.len())
                            .map(|index| quote::format_ident!("__redbdber_right_{index}"))
                            .collect::<Vec<_>>();
                        let left_patterns = fields
                            .named
                            .iter()
                            .zip(left.iter())
                            .map(|(field, binding)| {
                                let field_name = field
                                    .ident
                                    .as_ref()
                                    .expect("named field has an ident");
                                quote! {
                                    #field_name: #binding
                                }
                            });
                        let right_patterns = fields
                            .named
                            .iter()
                            .zip(right.iter())
                            .map(|(field, binding)| {
                                let field_name = field
                                    .ident
                                    .as_ref()
                                    .expect("named field has an ident");
                                quote! {
                                    #field_name: #binding
                                }
                            });
                        let comparisons = fields
                            .named
                            .iter()
                            .zip(left.iter().zip(right.iter()))
                            .map(|(field, (left, right))| {
                                let ty = &field.ty;
                                quote! {
                                    .then_with(|| {
                                        <#ty as ::redbdber::logical::ArchivedOrd>::cmp_archived_field(
                                            #left,
                                            #right,
                                        )
                                    })
                                }
                            });

                        quote! {
                            (
                                __RedbdberArchived::#variant_name {
                                    #( #left_patterns ),*
                                },
                                __RedbdberArchived::#variant_name {
                                    #( #right_patterns ),*
                                },
                            ) => {
                                ::core::cmp::Ordering::Equal #( #comparisons )*
                            },
                        }
                    }
                }
            });

            let cmp_body = quote! {
                type __RedbdberArchived = #rkyv::Archived<#name>;

                let variant_index = |value: &__RedbdberArchived| -> usize {
                    match value {
                        #( #tag_arms )*
                    }
                };

                match variant_index(a).cmp(&variant_index(b)) {
                    ::core::cmp::Ordering::Equal => match (a, b) {
                        #( #payload_arms )*
                        _ => ::core::unreachable!(
                            "equal enum variant indexes must identify the same variant"
                        ),
                    },
                    ordering => ordering,
                }
            };

            (order_schema, cmp_bounds, cmp_body)
        }
        Data::Union(_) => {
            return Err(Error::new_spanned(
                &input.ident,
                "ordering cannot be derived for unions",
            ));
        }
    };

    let cmp_where = if cmp_bounds.is_empty() {
        TokenStream2::new()
    } else {
        quote! {
            where
                #( #cmp_bounds, )*
        }
    };

    Ok(quote! {
        impl ::redbdber::logical::Orderable for #name {
            const ORDER_SCHEMA: &'static ::redbdber::logical::OrderSchema = #order_schema;
        }

        impl ::redbdber::logical::ArchivedOrd for #name
        #cmp_where
        {
            fn cmp_archived_field(
                a: &#rkyv::Archived<Self>,
                b: &#rkyv::Archived<Self>,
            ) -> ::core::cmp::Ordering {
                #cmp_body
            }
        }

        impl ::redbdber::logical::KeyOrd for #name {
            fn cmp_view(
                a: &Self::View<'_>,
                b: &Self::View<'_>,
            ) -> ::core::cmp::Ordering {
                <Self as ::redbdber::logical::ArchivedOrd>::cmp_archived_field(a, b)
            }
        }
    })
}

/// Ordering preserves the same declaration-shape distinction as storage:
/// named and unit declarations map to `Fields`, while unnamed declarations map
/// to `Tuple` even when empty.
fn struct_order_schema(fields: &Fields) -> TokenStream2 {
    match fields {
        Fields::Named(named) => {
            let entries = named.named.iter().map(|field| {
                let name = field
                    .ident
                    .as_ref()
                    .expect("named field has an ident")
                    .to_string();
                let ty = &field.ty;
                quote! {
                    ::redbdber::logical::OrderField {
                        name: #name,
                        schema: <#ty as ::redbdber::logical::Orderable>::ORDER_SCHEMA,
                    }
                }
            });
            quote! {
                &::redbdber::logical::OrderSchema::Fields(&[ #( #entries ),* ])
            }
        }
        Fields::Unnamed(unnamed) => {
            let entries = unnamed.unnamed.iter().map(|field| {
                let ty = &field.ty;
                quote! {
                    <#ty as ::redbdber::logical::Orderable>::ORDER_SCHEMA
                }
            });
            quote! {
                &::redbdber::logical::OrderSchema::Tuple(&[ #( #entries ),* ])
            }
        }
        Fields::Unit => quote! {
            &::redbdber::logical::OrderSchema::Fields(&[])
        },
    }
}

/// The `syn::Member` used to reach each field on the archived value, paired with
/// the field's declared type. Named fields reach by identifier, unnamed by
/// position.
fn field_members(fields: &Fields) -> Vec<(syn::Member, Type)> {
    fields
        .iter()
        .enumerate()
        .map(|(index, field)| {
            let member = match &field.ident {
                Some(name) => syn::Member::Named(name.clone()),
                None => syn::Member::Unnamed(syn::Index {
                    index: index as u32,
                    span: field.span(),
                }),
            };
            (member, field.ty.clone())
        })
        .collect()
}

// ------------------------------------------------------------------------- //
// Member collection and validation
// ------------------------------------------------------------------------- //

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

fn validate_admitted_shape(input: &DeriveInput) -> Result<(), Error> {
    validate_common_shape(input)?;
    reject_rkyv_type_generics(input)?;
    reject_rkyv_const_generics(input)?;
    reject_alignment_overrides(input)?;
    Ok(())
}

fn validate_newtype_shape(input: &DeriveInput) -> Result<(), Error> {
    reject_unions(input)?;
    reject_lifetimes(input)?;
    reject_newtype_type_generics(input)?;
    reject_newtype_const_generics(input)?;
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

fn reject_newtype_type_generics(input: &DeriveInput) -> Result<(), Error> {
    if let Some(param) = input.generics.type_params().next() {
        return Err(Error::new_spanned(
            param,
            "redbdber newtype mode does not support generic type parameters",
        ));
    }

    Ok(())
}

fn reject_newtype_const_generics(input: &DeriveInput) -> Result<(), Error> {
    if let Some(param) = input.generics.const_params().next() {
        return Err(Error::new_spanned(
            param,
            "redbdber newtype mode does not support const generic parameters",
        ));
    }

    Ok(())
}

/// Visible alignment overrides break the link between the source type and the
/// serialized layout the witness checks.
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

fn union_span(data: &Data) -> proc_macro2::Span {
    match data {
        Data::Union(data) => data.union_token.span,
        _ => proc_macro2::Span::call_site(),
    }
}

// ------------------------------------------------------------------------- //
// Emitted crate paths
// ------------------------------------------------------------------------- //

fn derive_rkyv_path() -> TokenStream2 {
    quote!(::redbdber::__private::rkyv)
}

fn rkyv_path() -> TokenStream2 {
    quote!(::redbdber::__private::rkyv)
}
