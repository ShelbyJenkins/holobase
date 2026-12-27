use super::*;

// ------------------------------------------------------------------------- //
// Admission items: STRUCTURE_CHECK + eager witness
// ------------------------------------------------------------------------- //

pub fn expand(input: &DeriveInput, runtime: &TokenStream2) -> Result<TokenStream2, Error> {
    let name = &input.ident;
    let member_types = collect_member_types(input)?;
    let structure_check = structure_check_tokens(&member_types, runtime);
    let rkyv = rkyv_path(runtime);

    // This is a canary for the generated align-one archived struct. It fails
    // closed on hidden fields or padding, but does not prove an archived graph.
    let size_sum = if matches!(input.data, Data::Struct(_)) {
        let sizes = member_types.iter().map(|ty| {
            quote_spanned! {ty.span()=>
                ::core::mem::size_of::<<#ty as #rkyv::Archive>::Archived>()
            }
        });
        quote! {
            #runtime::__private::assert_archived_size_sum::<Self>(
                0 #( + #sizes )*
            );
        }
    } else {
        TokenStream2::new()
    };

    Ok(quote! {
        #[allow(non_local_definitions)]
        impl #runtime::__private::RkyvAdmitted for #name {
            const STRUCTURE_CHECK: () = {
                #size_sum
                #structure_check
            };
        }

        const _: () = #runtime::__private::assert_storable::<#name>();
    })
}

fn structure_check_tokens(member_types: &[Type], runtime: &TokenStream2) -> TokenStream2 {
    let checks = member_types.iter().map(|ty| {
        quote_spanned! {ty.span()=>
            #runtime::__private::assert_storable::<#ty>();
        }
    });

    quote! {
        #( #checks )*
    }
}

fn collect_member_types(input: &DeriveInput) -> Result<Vec<Type>, Error> {
    let mut types = Vec::new();

    let mut push_fields = |fields: &Fields| -> Result<(), Error> {
        for field in fields {
            reject_borrowed(&field.ty)?;
            types.push(field.ty.clone());
        }
        Ok(())
    };

    match &input.data {
        Data::Struct(data) => push_fields(&data.fields)?,
        Data::Enum(data) => {
            for variant in &data.variants {
                push_fields(&variant.fields)?;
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
