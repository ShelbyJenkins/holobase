use super::*;

// ------------------------------------------------------------------------- //
// Comparison implementations
// ------------------------------------------------------------------------- //

pub fn expand(input: &DeriveInput, runtime: &TokenStream2) -> TokenStream2 {
    let name = &input.ident;
    let rkyv = rkyv_path(runtime);
    let (cmp_archived, cmp_key_part) = match &input.data {
        Data::Struct(data) => {
            let compare = |function: TokenStream2| {
                comparison_chain(data.fields.iter().enumerate().map(|(position, field)| {
                    let name = schema::field_name(field, runtime);
                    let step = quote_spanned! {field.ty.span()=>
                        #function::<Self, #name, #position>
                    };
                    quote!(#step(left, right))
                }))
            };
            (
                compare(quote!(#runtime::__private::cmp_field_at)),
                compare(quote!(#runtime::__private::cmp_key_field_at)),
            )
        }
        Data::Enum(data) => (
            archived_variant_match(data, name, runtime),
            key_variant_match(data, runtime),
        ),
        Data::Union(_) => unreachable!("unions were rejected above"),
    };

    quote! {
        impl #runtime::logical::Orderable for #name {
            fn cmp_key(left: &[u8], right: &[u8]) -> ::core::cmp::Ordering {
                <Self as #runtime::logical::Orderable>::cmp_key_part(
                    &#runtime::__private::StoredPart::root(left),
                    &#runtime::__private::StoredPart::root(right),
                )
            }

            fn cmp_archived(
                left: &#rkyv::Archived<Self>,
                right: &#rkyv::Archived<Self>,
            ) -> ::core::cmp::Ordering {
                #cmp_archived
            }

            #[inline(always)]
            fn cmp_key_part(
                left: &#runtime::__private::StoredPart<'_, #rkyv::Archived<Self>>,
                right: &#runtime::__private::StoredPart<'_, #rkyv::Archived<Self>>,
            ) -> ::core::cmp::Ordering {
                #cmp_key_part
            }
        }
    }
}

fn archived_variant_match(
    data: &DataEnum,
    item_name: &Ident,
    runtime: &TokenStream2,
) -> TokenStream2 {
    let rkyv = rkyv_path(runtime);
    let archived = format_ident!("Archived{}", item_name);
    let numbers = data.variants.iter().enumerate().map(|(number, variant)| {
        let variant_name = &variant.ident;
        quote!(#archived::#variant_name { .. } => #number)
    });
    let arms = data
        .variants
        .iter()
        .filter(|variant| !variant.fields.is_empty())
        .map(|variant| {
            let variant_name = &variant.ident;
            let left = (0..variant.fields.len())
                .map(|index| format_ident!("__holobase_left_{index}"))
                .collect::<Vec<_>>();
            let right = (0..variant.fields.len())
                .map(|index| format_ident!("__holobase_right_{index}"))
                .collect::<Vec<_>>();
            let comparison = comparison_chain(variant.fields.iter().zip(&left).zip(&right).map(
                |((field, left), right)| {
                    let ty = &field.ty;
                    quote!(<#ty as #runtime::logical::Orderable>::cmp_archived(#left, #right))
                },
            ));
            quote! {
                (
                    #archived::#variant_name( #( #left ),* ),
                    #archived::#variant_name( #( #right ),* ),
                ) => #comparison
            }
        });

    quote! {
        let number = |archived: &#rkyv::Archived<Self>| match archived {
            #( #numbers, )*
        };
        match (left, right) {
            #( #arms, )*
            _ => ::core::cmp::Ord::cmp(&number(left), &number(right)),
        }
    }
}

fn key_variant_match(data: &DataEnum, runtime: &TokenStream2) -> TokenStream2 {
    let rkyv = rkyv_path(runtime);
    let last = proc_macro2::Literal::usize_unsuffixed(data.variants.len() - 1);
    let mut ends = Vec::new();
    let arms = data
        .variants
        .iter()
        .enumerate()
        .filter(|(_, variant)| !variant.fields.is_empty())
        .map(|(number, variant)| {
            let number = proc_macro2::Literal::usize_unsuffixed(number);
            // An archived enum is `repr(u8)`: the variant's number, then its
            // fields, with no gap because every archived type has alignment one.
            let mut offset = quote!(1);
            let comparison = comparison_chain(variant.fields.iter().map(|field| {
                let ty = &field.ty;
                let compare = quote! {
                    <#ty as #runtime::logical::Orderable>::cmp_key_part(
                        &left.part(#offset),
                        &right.part(#offset),
                    )
                };
                offset.extend(quote!(+ ::core::mem::size_of::<#rkyv::Archived<#ty>>()));
                compare
            }));
            ends.push(offset);
            quote!(([#number], [#number]) => #comparison)
        })
        .collect::<Vec<_>>();

    quote! {
        const {
            let mut size = 1;
            #( if size < #ends { size = #ends; } )*
            #runtime::__private::assert_archived_size_sum::<Self>(size);
        }
        match (left.part::<u8>(0).bytes(), right.part::<u8>(0).bytes()) {
            #( #arms, )*
            ([left @ 0..=#last], [right @ 0..=#last]) => ::core::cmp::Ord::cmp(left, right),
            _ => #runtime::__private::Damaged::panic("no such variant"),
        }
    }
}

/// Joins comparisons so that each one runs only while those before it are equal.
/// A record without fields has none, so its values are all equal.
fn comparison_chain(mut comparisons: impl Iterator<Item = TokenStream2>) -> TokenStream2 {
    let first = comparisons
        .next()
        .unwrap_or_else(|| quote!(::core::cmp::Ordering::Equal));
    quote!(#first #( .then_with(|| #comparisons) )*)
}
