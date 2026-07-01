//! RedbDber - Derive Model
//! =======================
//!
//! Parsed macro input and normalized storage plans.

use std::collections::BTreeMap;

use syn::{
    parse::{Parse, ParseStream, Parser},
    spanned::Spanned,
};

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
`#[redbdber(...)]` needs at least one storage spec. There is no default codec, so the category is \
required:
  #[redbdber(key(native))]
  #[redbdber(value(encoded))]
  #[redbdber(value(encoded(rkyv)))]
Feature-gated encoded formats, such as encoded(serde_json), require their redbdber feature.";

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
        syn::parenthesized!(category in input);

        let category_ident: syn::Ident = category.parse()?;
        let kind = match category_ident.to_string().as_str() {
            "native" => {
                if !category.is_empty() {
                    return Err(category.error("`native` takes no format argument"));
                }
                StorageKind::Native
            }
            "encoded" => {
                if category.is_empty() {
                    StorageKind::Rkyv
                } else {
                    let format;
                    syn::parenthesized!(format in category);
                    let format_ident: syn::Ident = format.parse()?;

                    if !format.is_empty() {
                        return Err(format.error("encoded format takes exactly one identifier"));
                    }

                    if !category.is_empty() {
                        return Err(category.error("unexpected tokens after encoded format"));
                    }

                    match format_ident.to_string().as_str() {
                        "rkyv" => StorageKind::Rkyv,
                        "serde_json" => {
                            if !cfg!(feature = "serde-json") {
                                return Err(syn::Error::new(
                                    format_ident.span(),
                                    "`encoded(serde_json)` requires the `redbdber/serde-json` feature",
                                ));
                            }

                            StorageKind::SerdeJson
                        }
                        other => {
                            return Err(syn::Error::new(
                                format_ident.span(),
                                format!(
                                    "unknown encoded format `{other}`; expected `rkyv` or an \
                                     enabled encoded format"
                                ),
                            ));
                        }
                    }
                }
            }
            other => {
                return Err(syn::Error::new(
                    category_ident.span(),
                    format!("expected `native` or `encoded`, found `{other}`"),
                ));
            }
        };

        Ok(Self { role, kind })
    }
}

pub(crate) struct Plan {
    pub(crate) kinds: BTreeMap<StorageKind, Role>,
}

impl Plan {
    pub(crate) fn parse(attr: proc_macro2::TokenStream) -> syn::Result<Self> {
        let specs =
            syn::punctuated::Punctuated::<Spec, syn::Token![,]>::parse_terminated.parse2(attr)?;

        if specs.is_empty() {
            return Err(syn::Error::new(proc_macro2::Span::call_site(), DISCOVERY));
        }

        let mut kinds = BTreeMap::new();
        for spec in specs {
            kinds
                .entry(spec.kind)
                .and_modify(|role| {
                    if spec.role == Role::Key {
                        *role = Role::Key;
                    }
                })
                .or_insert(spec.role);
        }

        Ok(Self { kinds })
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
        Self {
            ident: original.ident.clone(),
            generics: original.generics.clone(),
            field_types: crate::fields::collect(&original.data),
            original,
        }
    }
}

impl Input {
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
                "native storage requires exactly one field; this type has none",
            )
        })?;

        if fields.next().is_some() {
            return Err(syn::Error::new_spanned(
                &self.ident,
                "native storage requires exactly one field; this type has more than one",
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
