//! RedbDber - Derive Fields
//! ========================
//!
//! Field type collection for rkyv admission bounds.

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
        syn::Fields::Named(fields) => {
            types.extend(fields.named.iter().map(|field| field.ty.clone()));
        }
        syn::Fields::Unnamed(fields) => {
            types.extend(fields.unnamed.iter().map(|field| field.ty.clone()));
        }
        syn::Fields::Unit => {}
    }
}
