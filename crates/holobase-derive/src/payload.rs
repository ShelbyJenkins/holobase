mod admission;
mod ordering;
mod schema;
mod view;

use super::*;
use input::Mode;

// ------------------------------------------------------------------------- //
// Top-level expansions
// ------------------------------------------------------------------------- //

pub fn expand(input: &DeriveInput, args: TokenStream2) -> Result<TokenStream2, Error> {
    let mode = Mode::parse(args)?;
    let runtime = resolve_runtime_path()?;

    match mode {
        Mode::Structural => expand_structural(input, &runtime),
        Mode::Newtype => expand_newtype(input, &runtime),
    }
}

fn expand_structural(input: &DeriveInput, runtime: &TokenStream2) -> Result<TokenStream2, Error> {
    input::validate_structural_shape(input)?;

    let name = &input.ident;
    let vis = &input.vis;
    let item = input;
    let rkyv = rkyv_path(runtime);
    let schema = schema::expand(input, runtime);
    let admission = admission::expand(input, runtime)?;
    let orderable = ordering::expand(input, runtime);
    let storable = view::storable_impl(input, runtime);
    let view = view::expand(input, runtime);

    // The archived type of an enum named `Tag` would be hidden, so it gets another name.
    let archived = format_ident!("Archived{}", name);
    let other_name = format_ident!("__HolobaseArchived{}", name);
    let is_hidden =
        matches!(&input.data, Data::Enum(data) if input::hidden_names(data).contains(&archived));
    let rename = is_hidden.then(|| quote!(#[rkyv(archived = #other_name)]));
    let alias = is_hidden.then(|| {
        quote! {
            /// The archived enum.
            #vis type #archived = #other_name;
        }
    });

    Ok(quote! {
        #[derive(#rkyv::Archive, #rkyv::Serialize, #rkyv::Deserialize)]
        #[rkyv(crate = #rkyv)]
        #rename
        #item

        #alias

        impl #runtime::__private::Sealed for #name {}

        #schema

        #admission

        #orderable

        #storable

        #view
    })
}

/// Delegates storage and comparison to the only field.
fn expand_newtype(input: &DeriveInput, runtime: &TokenStream2) -> Result<TokenStream2, Error> {
    let (member, inner) = input::validate_newtype_shape(input)?;

    let name = &input.ident;
    let rkyv = rkyv_path(runtime);
    let admission = admission::expand(input, runtime)?;
    let storable = quote!(<#inner as #runtime::logical::Storable>);
    let orderable = quote!(<#inner as #runtime::logical::Orderable>);

    Ok(quote! {
        #[derive(#rkyv::Archive, #rkyv::Serialize, #rkyv::Deserialize)]
        #[rkyv(crate = #rkyv)]
        #input

        impl #runtime::__private::Sealed for #name {}

        #admission

        impl #runtime::logical::Orderable for #name {
            fn cmp_key(left: &[u8], right: &[u8]) -> ::core::cmp::Ordering {
                #orderable::cmp_key(left, right)
            }

            fn cmp_archived(
                left: &#rkyv::Archived<Self>,
                right: &#rkyv::Archived<Self>,
            ) -> ::core::cmp::Ordering {
                #orderable::cmp_archived(&left.#member, &right.#member)
            }

            #[inline(always)]
            fn cmp_key_part(
                left: &#runtime::__private::StoredPart<'_, #rkyv::Archived<Self>>,
                right: &#runtime::__private::StoredPart<'_, #rkyv::Archived<Self>>,
            ) -> ::core::cmp::Ordering {
                #orderable::cmp_key_part(&left.part(0), &right.part(0))
            }
        }

        impl #runtime::logical::Storable for #name {
            const SCHEMA: &'static #runtime::__private::Schema = #storable::SCHEMA;
            const HAS_ZERO_WIDTH_SEQUENCE: bool = #storable::HAS_ZERO_WIDTH_SEQUENCE;
            const FIXED_WIDTH: ::core::option::Option<usize> = #storable::FIXED_WIDTH;
            type Input = #name;
            type Owned = #name;
            type View<'a> = Self;
            type Bytes<'a> = #storable::Bytes<'a>;
            type FieldView<'a> = Self;

            fn as_input(&self) -> &Self::Input {
                self
            }

            fn bytes(
                value: &Self::Input,
            ) -> ::core::result::Result<Self::Bytes<'_>, #runtime::logical::CodecErr> {
                #storable::bytes(#storable::as_input(&value.#member))
            }

            fn input_bytes(
                value: &Self::Input,
            ) -> ::core::result::Result<
                impl ::core::convert::AsRef<[u8]> + ::core::convert::Into<Self::Bytes<'_>> + '_,
                #runtime::logical::CodecErr,
            > {
                #storable::input_bytes(#storable::as_input(&value.#member))
            }

            fn view(bytes: &[u8]) -> Self {
                Self { #member: #storable::to_owned(#storable::view(bytes)) }
            }

            fn to_owned(view: Self) -> Self {
                view
            }

            fn view_field(field: &#rkyv::Archived<Self>) -> Self {
                <Self as #runtime::logical::Storable>::from_archived(field)
            }
        }
    })
}

fn rkyv_path(runtime: &TokenStream2) -> TokenStream2 {
    quote!(#runtime::__private::rkyv)
}
