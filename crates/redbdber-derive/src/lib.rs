//! redbdber-derive - storage and key derivation macros
//! ====================================================
//!
//! `#[redbdber::value]` emits the storage half of a logical root. The default
//! mode derives rkyv support, admission, and `Storable`; `newtype` mode delegates
//! root storage to one existing owned `Storable` field.
//!
//! `#[redbdber::key]` emits the same storage half plus interpreted ordering
//! machinery. Its default mode emits a structural `Orderable::cmp` program,
//! `spec` emits the shape and probes but leaves that program to the user, and
//! `newtype` delegates both root storage and ordering to one existing key.
//!
//! Enum variant tokens are exposed in a module named `<Type>Variants`, such as
//! `StatusVariants::Critical`, so a `spec` program can choose variant rank while
//! retaining typed payload probes.
//!
//! Any custom type used at a root or nested key position is annotated with
//! `#[redbdber::key]`. Root-only implementations remain inert until a table is
//! opened with that type as its key. Generated probes expose only typed fields
//! and ordering combinators; their whole-value handle remains private.

use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote, quote_spanned};
use syn::{
    Data, DataEnum, DataStruct, DeriveInput, Error, Fields, Ident, Token, Type, parse::Parser,
    parse_macro_input, punctuated::Punctuated, spanned::Spanned,
};

#[proc_macro_attribute]
pub fn value(args: TokenStream, item: TokenStream) -> TokenStream {
    let (newtype, spec) = match parse_modes(args, "value", false) {
        Ok(modes) => modes,
        Err(error) => return error.into_compile_error().into(),
    };

    debug_assert!(!spec);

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
    let (newtype, spec) = match parse_modes(args, "key", true) {
        Ok(modes) => modes,
        Err(error) => return error.into_compile_error().into(),
    };

    let input = parse_macro_input!(item as DeriveInput);
    let expansion = if newtype {
        expand_newtype_key(&input)
    } else {
        expand_key(&input, spec)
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

fn parse_modes(
    args: TokenStream,
    attribute: &'static str,
    allow_spec: bool,
) -> Result<(bool, bool), Error> {
    let parser = Punctuated::<Ident, Token![,]>::parse_terminated;
    let arguments = parser.parse(args)?;
    let mut newtype = false;
    let mut spec = false;

    for argument in arguments {
        let mode = argument.to_string();
        match mode.as_str() {
            "newtype" => {
                if newtype {
                    return Err(Error::new_spanned(argument, "duplicate `newtype` mode"));
                }
                newtype = true;
            }
            "spec" if allow_spec => {
                if spec {
                    return Err(Error::new_spanned(argument, "duplicate `spec` mode"));
                }
                spec = true;
            }
            _ if allow_spec => {
                return Err(Error::new_spanned(
                    argument,
                    format!("`#[redbdber::{attribute}]` accepts no argument, `spec`, or `newtype`"),
                ));
            }
            _ => {
                return Err(Error::new_spanned(
                    argument,
                    format!("`#[redbdber::{attribute}]` accepts no argument or `newtype`"),
                ));
            }
        }
    }

    if newtype && spec {
        return Err(Error::new(
            proc_macro2::Span::call_site(),
            "`#[redbdber::key]` does not support combining `spec` with `newtype`",
        ));
    }

    Ok((newtype, spec))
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

fn expand_key(input: &DeriveInput, spec: bool) -> Result<TokenStream2, Error> {
    let value = expand_value(input)?;
    let ordering = expand_ordering_impls(input, spec)?;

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

fn variant_storage_schema(fields: &Fields) -> TokenStream2 {
    match fields {
        Fields::Unit => quote! {
            &::redbdber::logical::StorageSchema::Leaf("unit")
        },
        _ => struct_storage_schema(fields),
    }
}

// ------------------------------------------------------------------------- //
// Storable implementations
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
// Interpreted ordering implementations
// ------------------------------------------------------------------------- //

fn expand_ordering_impls(input: &DeriveInput, spec: bool) -> Result<TokenStream2, Error> {
    match &input.data {
        Data::Struct(data) => expand_struct_ordering(input, data, spec),
        Data::Enum(data) => expand_enum_ordering(input, data, spec),
        Data::Union(_) => Err(Error::new_spanned(
            &input.ident,
            "ordering cannot be derived for unions",
        )),
    }
}

fn expand_newtype_ordering_impls(input: &DeriveInput) -> Result<TokenStream2, Error> {
    let name = &input.ident;
    let (inner, _, _) = collect_newtype_field(input)?;

    Ok(quote! {
        impl ::redbdber::__private::OrderShape for #name
        where
            #inner: ::redbdber::logical::Orderable,
        {
            type Probe<'a, M: ::redbdber::__private::Mode> =
                <#inner as ::redbdber::__private::OrderShape>::Probe<'a, M>
            where
                Self: 'a;

            const DECLARED: ::redbdber::__private::Declared =
                <#inner as ::redbdber::__private::OrderShape>::DECLARED;

            fn record_probe(
                side: ::redbdber::__private::ProbeSide,
            ) -> Self::Probe<'static, ::redbdber::__private::Record> {
                <#inner as ::redbdber::__private::OrderShape>::record_probe(side)
            }
        }

        impl ::redbdber::logical::Orderable for #name
        where
            #inner: ::redbdber::logical::Orderable,
        {
            fn cmp<'a, M: ::redbdber::__private::Mode>(
                left: ::redbdber::__private::Key<'a, M, Self>,
                right: ::redbdber::__private::Key<'a, M, Self>,
            ) -> ::redbdber::__private::Chain<M> {
                <#inner as ::redbdber::logical::Orderable>::cmp::<M>(left, right)
            }
        }

        impl ::redbdber::logical::KeyOrd for #name
        where
            #inner: ::redbdber::logical::KeyOrd
                + ::redbdber::logical::Storable<Input = #inner, Owned = #inner>,
        {
            fn cmp_view(
                left: &Self::View<'_>,
                right: &Self::View<'_>,
            ) -> ::core::cmp::Ordering {
                <#inner as ::redbdber::logical::KeyOrd>::cmp_view(left, right)
            }
        }
    })
}

fn expand_struct_ordering(
    input: &DeriveInput,
    data: &DataStruct,
    spec: bool,
) -> Result<TokenStream2, Error> {
    let name = &input.ident;
    let visibility = &input.vis;
    let hidden = format_ident!("__redbdber_order_{}", name);
    let fields = &data.fields;
    let types = fields
        .iter()
        .map(|field| field.ty.clone())
        .collect::<Vec<_>>();
    // Resolve field types at the annotated item's scope before referring to
    // them from the generated child module.
    let aliases = types
        .iter()
        .enumerate()
        .map(|(index, ty)| {
            format_ident!("__redbdber_order_{}_Field{}", name, index, span = ty.span())
        })
        .collect::<Vec<_>>();
    let alias_items = types
        .iter()
        .zip(aliases.iter())
        .map(|(ty, alias)| {
            quote_spanned! {ty.span()=>
                #[doc(hidden)]
                #[allow(non_camel_case_types, private_interfaces)]
                #visibility type #alias = #ty;
            }
        })
        .collect::<Vec<_>>();
    let cmp_bounds = archived_ord_where(&aliases);
    let declared = declared_struct_shape(fields);
    let slots = (0..fields.len())
        .map(|index| format_ident!("Slot{index}"))
        .collect::<Vec<_>>();
    let slot_items = slots.iter().map(|slot| quote!(pub struct #slot;));
    let cmp_body = structural_chain(fields, quote!(left), quote!(right));
    let mut whole_name = "__redbdber_whole".to_owned();
    while fields.iter().any(|field| {
        field
            .ident
            .as_ref()
            .is_some_and(|ident| ident.to_string().trim_start_matches("r#") == whole_name)
    }) {
        whole_name.push('_');
    }
    let whole = format_ident!("{}", whole_name);

    let (probe, record_probe, compare_probe) = match fields {
        Fields::Named(named) => {
            let definitions = named
                .named
                .iter()
                .zip(slots.iter())
                .zip(aliases.iter())
                .map(|((field, slot), alias)| {
                    let field_name = field.ident.as_ref().expect("named field has an ident");
                    quote! {
                        pub #field_name: ::redbdber::__private::Field<
                            'a,
                            M,
                            super::#alias,
                            #slot,
                        >
                    }
                });
            let records = named.named.iter().enumerate().map(|(index, field)| {
                let field_name = field.ident.as_ref().expect("named field has an ident");
                let field_string = field_name.to_string();
                quote! {
                    #field_name: ::redbdber::__private::Field::record_named(
                        side,
                        #index,
                        #field_string,
                    )
                }
            });
            let comparisons = named.named.iter().map(|field| {
                let field_name = field.ident.as_ref().expect("named field has an ident");
                quote! {
                    #field_name: ::redbdber::__private::Field::from_archived(&value.#field_name)
                }
            });

            (
                quote! {
                    pub struct Probe<'a, M: ::redbdber::__private::Mode>
                    {
                        #whole: ::redbdber::__private::Whole<'a, M, super::#name>,
                        #( #definitions, )*
                    }
                },
                quote! {
                    Probe {
                        #whole: ::redbdber::__private::Whole::from_side(side),
                        #( #records, )*
                    }
                },
                quote! {
                    Probe {
                        #whole: ::redbdber::__private::Whole::from_archived(value),
                        #( #comparisons, )*
                    }
                },
            )
        }
        Fields::Unnamed(unnamed) => {
            let definitions = unnamed
                .unnamed
                .iter()
                .zip(slots.iter())
                .zip(aliases.iter())
                .map(|((_field, slot), alias)| {
                    quote! {
                        pub ::redbdber::__private::Field<'a, M, super::#alias, #slot>
                    }
                });
            let records = unnamed.unnamed.iter().enumerate().map(|(index, _)| {
                quote! {
                    ::redbdber::__private::Field::record_positional(side, #index)
                }
            });
            let comparisons = unnamed.unnamed.iter().enumerate().map(|(index, _)| {
                let member = syn::Index::from(index);
                quote! {
                    ::redbdber::__private::Field::from_archived(&value.#member)
                }
            });

            (
                quote! {
                    pub struct Probe<'a, M: ::redbdber::__private::Mode>(
                        #( #definitions, )*
                        ::redbdber::__private::Whole<'a, M, super::#name>,
                    );
                },
                quote! {
                    Probe(
                        #( #records, )*
                        ::redbdber::__private::Whole::from_side(side),
                    )
                },
                quote! {
                    Probe(
                        #( #comparisons, )*
                        ::redbdber::__private::Whole::from_archived(value),
                    )
                },
            )
        }
        Fields::Unit => (
            quote! {
                pub struct Probe<'a, M: ::redbdber::__private::Mode> {
                    #whole: ::redbdber::__private::Whole<'a, M, super::#name>,
                }
            },
            quote! {
                Probe {
                    #whole: ::redbdber::__private::Whole::from_side(side),
                }
            },
            quote! {
                Probe {
                    #whole: ::redbdber::__private::Whole::from_archived(value),
                }
            },
        ),
    };

    let orderable = if spec {
        TokenStream2::new()
    } else {
        quote! {
            impl ::redbdber::logical::Orderable for super::#name
            #cmp_bounds
            {
                fn cmp<'a, M: ::redbdber::__private::Mode>(
                    left: ::redbdber::__private::Key<'a, M, Self>,
                    right: ::redbdber::__private::Key<'a, M, Self>,
                ) -> ::redbdber::__private::Chain<M> {
                    #cmp_body
                }
            }
        }
    };

    Ok(quote! {
        #( #alias_items )*

        #[doc(hidden)]
        #[allow(
            dead_code,
            non_snake_case,
            private_bounds,
            private_interfaces,
            unreachable_patterns
        )]
        #visibility mod #hidden {
            #( #slot_items )*

            #probe

            impl ::redbdber::__private::OrderShape for super::#name
            {
                type Probe<'a, M: ::redbdber::__private::Mode> = Probe<'a, M>
                where
                    Self: 'a;

                const DECLARED: ::redbdber::__private::Declared = #declared;

                fn record_probe(
                    side: ::redbdber::__private::ProbeSide,
                ) -> Self::Probe<'static, ::redbdber::__private::Record> {
                    #record_probe
                }
            }

            #orderable

            impl ::redbdber::__private::ArchivedOrd for super::#name
            where
                super::#name: ::redbdber::logical::Orderable,
            {
                fn compare_probe<'a>(
                    value: &'a ::redbdber::__private::rkyv::Archived<Self>,
                ) -> ::redbdber::__private::Key<'a, ::redbdber::__private::Compare, Self> {
                    #compare_probe
                }
            }

            impl ::redbdber::logical::KeyOrd for super::#name
            where
                super::#name: ::redbdber::__private::ArchivedOrd,
            {
                fn cmp_view(
                    left: &Self::View<'_>,
                    right: &Self::View<'_>,
                ) -> ::core::cmp::Ordering {
                    ::redbdber::__private::compare_archived::<Self>(*left, *right)
                }
            }
        }
    })
}

fn expand_enum_ordering(
    input: &DeriveInput,
    data: &DataEnum,
    spec: bool,
) -> Result<TokenStream2, Error> {
    let name = &input.ident;
    let visibility = &input.vis;
    let hidden = format_ident!("__redbdber_order_{}", name);
    let variants_module = format_ident!("{}Variants", name);
    let rkyv = rkyv_path();
    // Resolve payload types at the annotated item's scope before referring to
    // them from the generated child module.
    let variant_aliases = data
        .variants
        .iter()
        .enumerate()
        .map(|(variant_index, variant)| {
            variant
                .fields
                .iter()
                .enumerate()
                .map(|(field_index, field)| {
                    format_ident!(
                        "__redbdber_order_{}_Variant{}_Field{}",
                        name,
                        variant_index,
                        field_index,
                        span = field.ty.span()
                    )
                })
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    let aliases = variant_aliases
        .iter()
        .flatten()
        .cloned()
        .collect::<Vec<_>>();
    let alias_items = data
        .variants
        .iter()
        .zip(variant_aliases.iter())
        .flat_map(|(variant, aliases)| {
            variant
                .fields
                .iter()
                .zip(aliases.iter())
                .map(|(field, alias)| {
                    let ty = &field.ty;
                    quote_spanned! {ty.span()=>
                        #[doc(hidden)]
                        #[allow(non_camel_case_types, private_interfaces)]
                        #visibility type #alias = #ty;
                    }
                })
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    let cmp_bounds = archived_ord_where(&aliases);

    let mut token_items = Vec::new();
    let mut slot_items = Vec::new();
    let mut payload_items = Vec::new();
    let mut declared_variants = Vec::new();
    let mut variant_impls = Vec::new();
    let mut default_arms = Vec::new();

    for (variant_index, variant) in data.variants.iter().enumerate() {
        let variant_ident = &variant.ident;
        let variant_name = variant_ident.to_string();
        let payload_name = format_ident!("Variant{variant_index}Payload");
        let aliases = &variant_aliases[variant_index];
        let slots = (0..variant.fields.len())
            .map(|field_index| format_ident!("Variant{variant_index}Slot{field_index}"))
            .collect::<Vec<_>>();

        let token_doc = format!("Ordering token for `{variant_name}`.");
        token_items.push(quote! {
            #[doc = #token_doc]
            pub struct #variant_ident;
        });
        slot_items.extend(slots.iter().map(|slot| quote!(pub struct #slot;)));

        let declared_payload = declared_variant_payload(&variant.fields);
        declared_variants.push(quote! {
            ::redbdber::__private::DeclaredVariant {
                name: #variant_name,
                payload: #declared_payload,
            }
        });

        let (payload_type, project_body, probe_body, arm_body) = match &variant.fields {
            Fields::Unit => (
                quote!(()),
                quote! {
                    type Archived = #rkyv::Archived<super::#name>;
                    match key.__redbdber_whole.archived() {
                        Archived::#variant_ident => ::core::option::Option::Some(()),
                        _ => ::core::option::Option::None,
                    }
                },
                quote! {
                    let _ = side;
                    ()
                },
                quote! {
                    let _ = (left, right);
                    ::redbdber::__private::Chain::<M>::equal()
                },
            ),
            Fields::Unnamed(unnamed) if unnamed.unnamed.is_empty() => (
                quote!(()),
                quote! {
                    type Archived = #rkyv::Archived<super::#name>;
                    match key.__redbdber_whole.archived() {
                        Archived::#variant_ident() => ::core::option::Option::Some(()),
                        _ => ::core::option::Option::None,
                    }
                },
                quote! {
                    let _ = side;
                    ()
                },
                quote! {
                    let _ = (left, right);
                    ::redbdber::__private::Chain::<M>::equal()
                },
            ),
            Fields::Named(named) if named.named.is_empty() => (
                quote!(()),
                quote! {
                    type Archived = #rkyv::Archived<super::#name>;
                    match key.__redbdber_whole.archived() {
                        Archived::#variant_ident {} => ::core::option::Option::Some(()),
                        _ => ::core::option::Option::None,
                    }
                },
                quote! {
                    let _ = side;
                    ()
                },
                quote! {
                    let _ = (left, right);
                    ::redbdber::__private::Chain::<M>::equal()
                },
            ),
            Fields::Unnamed(unnamed) => {
                let definitions = unnamed
                    .unnamed
                    .iter()
                    .zip(slots.iter())
                    .zip(aliases.iter())
                    .map(|((_field, slot), alias)| {
                        quote! {
                            pub ::redbdber::__private::Field<
                                'a,
                                M,
                                super::#alias,
                                #slot,
                            >
                        }
                    });
                payload_items.push(quote! {
                    pub struct #payload_name<'a, M: ::redbdber::__private::Mode>(
                        #( #definitions, )*
                    );
                });

                let bindings = (0..unnamed.unnamed.len())
                    .map(|index| format_ident!("__redbdber_field_{index}"))
                    .collect::<Vec<_>>();
                let pattern_bindings = bindings
                    .iter()
                    .map(|binding| quote!(#binding))
                    .collect::<Vec<_>>();
                let projects = bindings
                    .iter()
                    .map(|binding| {
                        quote! {
                            ::redbdber::__private::Field::from_archived(#binding)
                        }
                    })
                    .collect::<Vec<_>>();
                let records = unnamed
                    .unnamed
                    .iter()
                    .enumerate()
                    .map(|(index, _)| {
                        quote! {
                            ::redbdber::__private::Field::record_positional(side, #index)
                        }
                    })
                    .collect::<Vec<_>>();
                let chain = structural_chain(&variant.fields, quote!(left), quote!(right));

                (
                    quote!(#payload_name<'a, M>),
                    quote! {
                        type Archived = #rkyv::Archived<super::#name>;
                        match key.__redbdber_whole.archived() {
                            Archived::#variant_ident( #( #pattern_bindings ),* ) => {
                                ::core::option::Option::Some(#payload_name(
                                    #( #projects, )*
                                ))
                            }
                            _ => ::core::option::Option::None,
                        }
                    },
                    quote! {
                        #payload_name(
                            #( #records, )*
                        )
                    },
                    chain,
                )
            }
            Fields::Named(named) => {
                let definitions = named
                    .named
                    .iter()
                    .zip(slots.iter())
                    .zip(aliases.iter())
                    .map(|((field, slot), alias)| {
                        let field_name = field.ident.as_ref().expect("named field has an ident");
                        quote! {
                            pub #field_name: ::redbdber::__private::Field<
                                'a,
                                M,
                                super::#alias,
                                #slot,
                            >
                        }
                    });
                payload_items.push(quote! {
                    pub struct #payload_name<'a, M: ::redbdber::__private::Mode> {
                        #( #definitions, )*
                    }
                });

                let bindings = (0..named.named.len())
                    .map(|index| format_ident!("__redbdber_field_{index}"))
                    .collect::<Vec<_>>();
                let patterns = named
                    .named
                    .iter()
                    .zip(bindings.iter())
                    .map(|(field, binding)| {
                        let field_name = field.ident.as_ref().expect("named field has an ident");
                        quote!(#field_name: #binding)
                    })
                    .collect::<Vec<_>>();
                let projects = named
                    .named
                    .iter()
                    .zip(bindings.iter())
                    .map(|(field, binding)| {
                        let field_name = field.ident.as_ref().expect("named field has an ident");
                        quote! {
                            #field_name: ::redbdber::__private::Field::from_archived(#binding)
                        }
                    })
                    .collect::<Vec<_>>();
                let records = named
                    .named
                    .iter()
                    .enumerate()
                    .map(|(index, field)| {
                        let field_name = field.ident.as_ref().expect("named field has an ident");
                        let field_string = field_name.to_string();
                        quote! {
                            #field_name: ::redbdber::__private::Field::record_named(
                                side,
                                #index,
                                #field_string,
                            )
                        }
                    })
                    .collect::<Vec<_>>();
                let chain = structural_chain(&variant.fields, quote!(left), quote!(right));

                (
                    quote!(#payload_name<'a, M>),
                    quote! {
                        type Archived = #rkyv::Archived<super::#name>;
                        match key.__redbdber_whole.archived() {
                            Archived::#variant_ident { #( #patterns ),* } => {
                                ::core::option::Option::Some(#payload_name {
                                    #( #projects, )*
                                })
                            }
                            _ => ::core::option::Option::None,
                        }
                    },
                    quote! {
                        #payload_name {
                            #( #records, )*
                        }
                    },
                    chain,
                )
            }
        };

        variant_impls.push(quote! {
            impl ::redbdber::__private::VariantOf<super::#name>
                for super::#variants_module::#variant_ident
            {
                const NAME: &'static str = #variant_name;

                type Payload<'a, M: ::redbdber::__private::Mode> = #payload_type
                where
                    super::#name: 'a;

                fn project<'a>(
                    key: &::redbdber::__private::Key<
                        'a,
                        ::redbdber::__private::Compare,
                        super::#name,
                    >,
                ) -> ::core::option::Option<
                    Self::Payload<'a, ::redbdber::__private::Compare>,
                > {
                    #project_body
                }

                fn probe<'a>(
                    side: ::redbdber::__private::ProbeSide,
                ) -> Self::Payload<'a, ::redbdber::__private::Record> {
                    #probe_body
                }
            }
        });

        default_arms.push(quote! {
            let variants = variants.arm::<super::#variants_module::#variant_ident>(
                |left, right| {
                    #arm_body
                },
            );
        });
    }

    let orderable = if spec {
        TokenStream2::new()
    } else {
        quote! {
            impl ::redbdber::logical::Orderable for super::#name
            #cmp_bounds
            {
                fn cmp<'a, M: ::redbdber::__private::Mode>(
                    left: ::redbdber::__private::Key<'a, M, Self>,
                    right: ::redbdber::__private::Key<'a, M, Self>,
                ) -> ::redbdber::__private::Chain<M> {
                    let variants =
                        ::redbdber::__private::Chain::<M>::by_variants::<super::#name>(
                            left,
                            right,
                        );
                    #( #default_arms )*
                    variants.finish()
                }
            }
        }
    };

    let variants_doc = format!(
        "Variant tokens for `{name}` ordering programs. Arm order determines variant rank."
    );

    Ok(quote! {
        #( #alias_items )*

        #[doc = #variants_doc]
        #[allow(dead_code, non_camel_case_types, non_snake_case)]
        #visibility mod #variants_module {
            #( #token_items )*
        }

        #[doc(hidden)]
        #[allow(
            dead_code,
            non_snake_case,
            private_bounds,
            private_interfaces,
            unreachable_patterns
        )]
        #visibility mod #hidden {
            #( #slot_items )*
            #( #payload_items )*

            pub struct Probe<'a, M: ::redbdber::__private::Mode> {
                __redbdber_whole: ::redbdber::__private::Whole<'a, M, super::#name>,
            }

            impl ::redbdber::__private::OrderShape for super::#name
            {
                type Probe<'a, M: ::redbdber::__private::Mode> = Probe<'a, M>
                where
                    Self: 'a;

                const DECLARED: ::redbdber::__private::Declared =
                    ::redbdber::__private::Declared::Variants(&[
                        #( #declared_variants ),*
                    ]);

                fn record_probe(
                    side: ::redbdber::__private::ProbeSide,
                ) -> Self::Probe<'static, ::redbdber::__private::Record> {
                    Probe {
                        __redbdber_whole: ::redbdber::__private::Whole::from_side(side),
                    }
                }
            }

            impl ::redbdber::__private::VariantShape for super::#name
            {
                fn record_side<'a>(
                    key: &::redbdber::__private::Key<
                        'a,
                        ::redbdber::__private::Record,
                        Self,
                    >,
                ) -> ::redbdber::__private::ProbeSide {
                    key.__redbdber_whole.side()
                }
            }

            #( #variant_impls )*

            #orderable

            impl ::redbdber::__private::ArchivedOrd for super::#name
            where
                super::#name: ::redbdber::logical::Orderable,
            {
                fn compare_probe<'a>(
                    value: &'a ::redbdber::__private::rkyv::Archived<Self>,
                ) -> ::redbdber::__private::Key<'a, ::redbdber::__private::Compare, Self> {
                    Probe {
                        __redbdber_whole: ::redbdber::__private::Whole::from_archived(value),
                    }
                }
            }

            impl ::redbdber::logical::KeyOrd for super::#name
            where
                super::#name: ::redbdber::__private::ArchivedOrd,
            {
                fn cmp_view(
                    left: &Self::View<'_>,
                    right: &Self::View<'_>,
                ) -> ::core::cmp::Ordering {
                    ::redbdber::__private::compare_archived::<Self>(*left, *right)
                }
            }
        }
    })
}

fn archived_ord_where(aliases: &[Ident]) -> TokenStream2 {
    if aliases.is_empty() {
        return TokenStream2::new();
    }

    let predicates = aliases.iter().map(|alias| {
        quote_spanned! {alias.span()=>
            super::#alias: ::redbdber::__private::ArchivedOrd
        }
    });

    quote! {
        where
            #( #predicates, )*
    }
}

fn declared_struct_shape(fields: &Fields) -> TokenStream2 {
    match fields {
        Fields::Named(named) => {
            let names = named.named.iter().map(|field| {
                field
                    .ident
                    .as_ref()
                    .expect("named field has an ident")
                    .to_string()
            });
            quote! {
                ::redbdber::__private::Declared::Fields(&[ #( #names ),* ])
            }
        }
        Fields::Unnamed(unnamed) => {
            let length = unnamed.unnamed.len();
            quote! {
                ::redbdber::__private::Declared::Tuple(#length)
            }
        }
        Fields::Unit => quote! {
            ::redbdber::__private::Declared::Fields(&[])
        },
    }
}

fn declared_variant_payload(fields: &Fields) -> TokenStream2 {
    match fields {
        Fields::Unit => quote! {
            ::redbdber::__private::DeclaredPayload::Unit
        },
        Fields::Unnamed(unnamed) => {
            let length = unnamed.unnamed.len();
            quote! {
                ::redbdber::__private::DeclaredPayload::Tuple(#length)
            }
        }
        Fields::Named(named) => {
            let names = named.named.iter().map(|field| {
                field
                    .ident
                    .as_ref()
                    .expect("named field has an ident")
                    .to_string()
            });
            quote! {
                ::redbdber::__private::DeclaredPayload::Fields(&[ #( #names ),* ])
            }
        }
    }
}

fn structural_chain(fields: &Fields, left: TokenStream2, right: TokenStream2) -> TokenStream2 {
    let comparisons = fields.iter().enumerate().map(|(index, field)| {
        let member = match &field.ident {
            Some(name) => syn::Member::Named(name.clone()),
            None => syn::Member::Unnamed(syn::Index {
                index: index as u32,
                span: field.span(),
            }),
        };

        quote! {
            let order = order.then_with(|| #left.#member.cmp(&#right.#member));
        }
    });

    quote! {
        let order = ::redbdber::__private::Chain::<M>::equal();
        #( #comparisons )*
        order
    }
}

// ------------------------------------------------------------------------- //
// Member collection and validation
// ------------------------------------------------------------------------- //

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
