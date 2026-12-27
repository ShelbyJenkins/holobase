use super::*;

// ------------------------------------------------------------------------- //
// Logical schema construction
// ------------------------------------------------------------------------- //

pub fn expand(input: &DeriveInput, runtime: &TokenStream2) -> TokenStream2 {
    let name = &input.ident;
    match &input.data {
        Data::Struct(data) => struct_logical_schema(&data.fields, name, runtime),
        Data::Enum(data) => enum_logical_schema(data, name, runtime),
        Data::Union(_) => unreachable!("unions were rejected above"),
    }
}

fn struct_logical_schema(
    fields: &Fields,
    item_name: &Ident,
    runtime: &TokenStream2,
) -> TokenStream2 {
    let rkyv = rkyv_path(runtime);
    let declarations = fields.iter().map(|field| {
        let member = &field.ident;
        let name = field_name(field, runtime);
        let ty = &field.ty;
        let value = quote_spanned!(ty.span()=> type Value = #ty;);
        quote! {
            impl #runtime::__private::FieldSchema<#name> for #item_name {
                #value
                const ARCHIVED_OFFSET: usize =
                    ::core::mem::offset_of!(#rkyv::Archived<Self>, #member);

                #[inline(always)]
                fn project(&self) -> &Self::Value {
                    &self.#member
                }

                #[inline(always)]
                fn project_archived(
                    record: &#rkyv::Archived<Self>,
                ) -> &#rkyv::Archived<Self::Value> {
                    &record.#member
                }
            }
        }
    });
    let descriptors = fields.iter().map(|field| {
        let name = field_name(field, runtime);
        quote_spanned! {field.ty.span()=>
            #runtime::__private::FieldDesc::of::<Self, #name>()
        }
    });
    let field_count = fields.len();

    quote! {
        #( #declarations )*

        impl #runtime::__private::FieldsSchema for #item_name {
            const FIELDS: &'static [#runtime::__private::FieldDesc] = &[ #( #descriptors ),* ];
        }

        const _: () = #runtime::__private::FieldDesc::assert_catalog::<#item_name, #field_count>();
    }
}

fn enum_logical_schema(data: &DataEnum, item_name: &Ident, runtime: &TokenStream2) -> TokenStream2 {
    let names = data
        .variants
        .iter()
        .map(|variant| type_level_name(&variant.ident, runtime))
        .collect::<Vec<_>>();
    let payloads = data.variants.iter().map(|variant| {
        let types = variant.fields.iter().map(|field| &field.ty);
        quote_spanned!(variant.span()=> type Payload = (#( #types, )*);)
    });

    quote! {
        #(
            impl #runtime::__private::VariantSchema<#names> for #item_name {
                #payloads
            }
        )*

        impl #runtime::__private::VariantsSchema for #item_name {
            const VARIANTS: &'static [#runtime::__private::VariantDesc] = &[
                #( #runtime::__private::VariantDesc::of::<Self, #names>() ),*
            ];
        }
    }
}

pub fn field_name(field: &syn::Field, runtime: &TokenStream2) -> TokenStream2 {
    let name = field.ident.as_ref().expect("named field has an ident");
    type_level_name(name, runtime)
}

fn type_level_name(name: &Ident, runtime: &TokenStream2) -> TokenStream2 {
    let name = name.unraw().to_string();
    quote!(#runtime::__private::tstr::TS!(#name))
}
