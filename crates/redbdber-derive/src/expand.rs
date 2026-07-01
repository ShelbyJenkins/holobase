//! RedbDber - Derive Expansion
//! ===========================
//!
//! Token generation for native and rkyv storage support.

use proc_macro2::TokenStream;
use quote::quote;

use crate::model::{Input, Plan, Role, StorageKind};

pub(crate) fn expand(input: &Input, plan: &Plan) -> syn::Result<TokenStream> {
    let original = &input.original;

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

    let mut impls = TokenStream::new();
    for (kind, role) in &plan.kinds {
        match kind {
            StorageKind::Native => impls.extend(native_impl(input)?),
            StorageKind::Rkyv => impls.extend(rkyv_impls(input, *role)),
            StorageKind::SerdeJson => {}
        }
    }

    Ok(quote! {
        #prelude
        #original
        #impls
    })
}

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

fn rkyv_impls(input: &Input, role: Role) -> TokenStream {
    let admitted = admitted_impl(input);
    let witness = witness(input);
    let key = match role {
        Role::Value => TokenStream::new(),
        Role::Key => key_impl(input),
    };

    quote! {
        #admitted
        #witness
        #key
    }
}

fn admitted_impl(input: &Input) -> TokenStream {
    let ident = &input.ident;
    let mut generics = input.generics.clone();
    add_field_bounds(&mut generics, &input.field_types);
    let (impl_generics, type_generics, where_clause) = generics.split_for_impl();

    quote! {
        unsafe impl #impl_generics ::redbdber::__private::RkyvAdmitted
            for #ident #type_generics
        #where_clause
        {}
    }
}

fn witness(input: &Input) -> TokenStream {
    let ident = &input.ident;
    quote! {
        const _: () = ::redbdber::__private::assert_root_align_1::<#ident>();
    }
}

fn key_impl(input: &Input) -> TokenStream {
    let ident = &input.ident;
    quote! {
        impl ::redbdber::__private::RkyvKey for #ident {}
    }
}

fn add_field_bounds(generics: &mut syn::Generics, field_types: &[syn::Type]) {
    if field_types.is_empty() {
        return;
    }

    let where_clause = generics.make_where_clause();
    for ty in field_types {
        where_clause
            .predicates
            .push(syn::parse_quote!(#ty: ::redbdber::__private::RkyvAdmitted));
    }
}
