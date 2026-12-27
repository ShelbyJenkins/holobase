use super::*;

// ------------------------------------------------------------------------- //
// Storable implementations
// ------------------------------------------------------------------------- //

// The signatures spell out the associated types, because `Self::View` could also
// mean a variant with that name.
pub fn storable_impl(input: &DeriveInput, runtime: &TokenStream2) -> TokenStream2 {
    let name = &input.ident;
    let rkyv = rkyv_path(runtime);
    let root = quote!(#runtime::__private::StoredPart::root);
    let (schema, view_type, view, archived) = if matches!(input.data, Data::Enum(_)) {
        (
            quote!(variants(<Self as #runtime::__private::VariantsSchema>::VARIANTS)),
            quote!(&'a <#name as #rkyv::Archive>::Archived),
            quote!(#root(bytes).check()),
            quote!(view),
        )
    } else {
        let view = view_name(name);
        (
            quote!(fields(<Self as #runtime::__private::FieldsSchema>::FIELDS)),
            quote!(#view<'a>),
            quote!(#view(bytes)),
            quote!(#root(view.0).check()),
        )
    };

    quote! {
        #[allow(non_local_definitions)]
        impl #runtime::logical::Storable for #name {
            const SCHEMA: &'static #runtime::__private::Schema =
                &#runtime::__private::Schema::#schema;

            type Input = #name;
            type Owned = #name;
            type View<'a> = #view_type;
            type Bytes<'a> = #rkyv::util::AlignedVec;
            type FieldView<'a> = &'a #rkyv::Archived<Self>;

            fn as_input(&self) -> &#name {
                self
            }

            fn bytes(
                value: &#name,
            ) -> ::core::result::Result<#rkyv::util::AlignedVec, #runtime::logical::CodecErr> {
                #runtime::__private::to_bytes(value)
            }

            fn view(bytes: &[u8]) -> <Self as #runtime::logical::Storable>::View<'_> {
                #view
            }

            fn to_owned(view: <Self as #runtime::logical::Storable>::View<'_>) -> #name {
                <#name as #runtime::logical::Storable>::from_archived(#archived)
            }

            fn view_field(field: &#rkyv::Archived<Self>) -> &#rkyv::Archived<Self> {
                field
            }
        }
    }
}

fn view_name(record: &Ident) -> Ident {
    format_ident!("{}View", record)
}

/// Writes the view of a record, which has a function for each field.
pub fn expand(input: &DeriveInput, runtime: &TokenStream2) -> Option<TokenStream2> {
    let Data::Struct(data) = &input.data else {
        return None;
    };
    let name = &input.ident;
    let vis = &input.vis;
    let view = view_name(name);
    let doc = format!("`{name}` as it is stored. Each function checks and returns one field.");
    let functions = data.fields.iter().map(|field| {
        let vis = &field.vis;
        let member = &field.ident;
        let field_name = schema::field_name(field, runtime);
        let value = quote!(#runtime::__private::FieldValue<#name, #field_name>);
        let mut ty = field.ty.to_token_stream();
        // `Self` would be the view here.
        if ty.to_string().contains("Self") {
            ty = value.clone();
        }
        quote! {
            /// Checks and returns this field.
            #vis fn #member(&self) -> <#ty as #runtime::logical::Storable>::FieldView<'stored> {
                <#value as #runtime::logical::Storable>::view_field(
                    <#name as #runtime::__private::FieldSchema<#field_name>>::read(self.0),
                )
            }
        }
    });

    Some(quote! {
        #[doc = #doc]
        #[derive(::core::clone::Clone, ::core::marker::Copy)]
        #vis struct #view<'stored>(&'stored [u8]);

        impl<'stored> #view<'stored> {
            #( #functions )*
        }
    })
}
