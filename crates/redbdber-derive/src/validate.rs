//! RedbDber - Derive Validation
//! ============================
//!
//! Shape and attribute checks for requested storage kinds.

use crate::model::{Plan, StorageKind};

pub(crate) fn validate(input: &syn::DeriveInput, plan: &Plan) -> syn::Result<()> {
    if matches!(input.data, syn::Data::Union(_)) {
        return Err(syn::Error::new_spanned(
            &input.ident,
            "redbdber does not support unions",
        ));
    }

    if let Some(lifetime) = input.generics.lifetimes().next() {
        return Err(syn::Error::new_spanned(
            lifetime,
            "redbdber payloads with lifetime parameters are not supported",
        ));
    }

    if plan.kinds.contains_key(&StorageKind::Native) {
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
        if let Some(param) = input.generics.type_params().next() {
            return Err(syn::Error::new_spanned(
                param,
                "rkyv payloads cannot be generic: a stored type's archived layout is part of the \
                 on-disk format, so a type parameter would make that layout, including its \
                 alignment, depend on the instantiation. Use a concrete type per stored shape.",
            ));
        }

        if let Some(param) = input.generics.const_params().next() {
            return Err(syn::Error::new_spanned(
                param,
                "rkyv payloads cannot be const-generic: the archived layout is part of the \
                 on-disk format. Use a concrete type per stored shape.",
            ));
        }

        reject_repr_align(&input.attrs)?;
        reject_rkyv_attrs(&input.attrs)?;
        match &input.data {
            syn::Data::Struct(data) => reject_field_rkyv_attrs(&data.fields)?,
            syn::Data::Enum(data) => {
                for variant in &data.variants {
                    reject_rkyv_attrs(&variant.attrs)?;
                    reject_field_rkyv_attrs(&variant.fields)?;
                }
            }
            syn::Data::Union(_) => {}
        }
    }

    Ok(())
}

fn reject_field_rkyv_attrs(fields: &syn::Fields) -> syn::Result<()> {
    match fields {
        syn::Fields::Named(fields) => {
            for field in &fields.named {
                reject_rkyv_attrs(&field.attrs)?;
            }
        }
        syn::Fields::Unnamed(fields) => {
            for field in &fields.unnamed {
                reject_rkyv_attrs(&field.attrs)?;
            }
        }
        syn::Fields::Unit => {}
    }
    Ok(())
}

fn reject_rkyv_attrs(attrs: &[syn::Attribute]) -> syn::Result<()> {
    for attr in attrs {
        if attr.path().is_ident("rkyv") {
            return Err(syn::Error::new_spanned(
                attr,
                "custom #[rkyv(...)] attributes are not supported on redbdber payloads",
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
                return Err(
                    meta.error("#[repr(align(...))] is not supported on redbdber rkyv payloads")
                );
            }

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
