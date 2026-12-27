//! holobase-derive - storage and structural ordering macros
//! =========================================================
//!
//! `#[holobase]` derives rkyv storage, admission, `Storable`, and archived-field
//! comparison for a logical root. Fields and enum variants compare ascending in
//! declaration order. A struct `Human` also gets a `HumanView`, with a function
//! for each field.
//!
//! `#[holobase(newtype)]` goes on a struct with one field and hands everything
//! on to it. In the database file the struct is that field.
//!

mod database;
mod record_table;

use proc_macro::TokenStream;
use proc_macro_crate::{FoundCrate, crate_name};
use proc_macro2::{TokenStream as TokenStream2, TokenTree};
use quote::{ToTokens, format_ident, quote, quote_spanned};
use syn::{
    Data, DataEnum, DeriveInput, Error, Fields, Ident, Token, Type, ext::IdentExt, parse::Parser,
    parse_macro_input, punctuated::Punctuated, spanned::Spanned,
};

fn path_is_unraw_ident(path: &syn::Path, expected: &str) -> bool {
    path.get_ident()
        .is_some_and(|identifier| identifier.unraw() == expected)
}

struct Version(syn::LitInt);

impl syn::parse::Parse for Version {
    fn parse(input: syn::parse::ParseStream<'_>) -> Result<Self, Error> {
        let literal = input.parse::<syn::LitInt>()?;
        if !matches!(literal.suffix(), "" | "u64") {
            return Err(Error::new(
                literal.span(),
                "use an unsuffixed version or a `u64`",
            ));
        }
        if literal.base10_parse::<core::num::NonZeroU64>().is_err() {
            return Err(Error::new(
                literal.span(),
                "version must be a nonzero `u64`",
            ));
        }
        Ok(Self(literal))
    }
}

#[proc_macro_attribute]
pub fn holobase(args: TokenStream, item: TokenStream) -> TokenStream {
    let original_item = TokenStream2::from(item.clone());
    let input = match syn::parse::<DeriveInput>(item) {
        Ok(input) => input,
        Err(error) => {
            let error = error.into_compile_error();
            return quote!(#original_item #error).into();
        }
    };

    let mode = match parse_mode(args.into()) {
        Ok(mode) => mode,
        Err(error) => return item_with_error(&input, error).into(),
    };
    let runtime = match resolve_runtime_path() {
        Ok(runtime) => runtime,
        Err(error) => return item_with_error(&input, error).into(),
    };

    let expansion = match mode {
        Mode::Structural => expand_structural(&input, &runtime),
        Mode::Newtype => expand_newtype(&input, &runtime),
    };

    match expansion {
        Ok(expansion) => expansion.into(),
        Err(error) => item_with_error(&input, error).into(),
    }
}

/// Declares a table by its key, record, name and version, and its indexes.
/// Doc comments go in front of the key and of each index.
///
/// ```ignore
/// record_table!(u64, Human, pub Humans, 1);
/// // Also declares `HumansIndexedReader`, with a function for each index.
/// record_table!(u64, Human, pub HumansIndexed, 1, indexes(unique email, many created));
/// ```
#[proc_macro]
pub fn record_table(input: TokenStream) -> TokenStream {
    let table = parse_macro_input!(input as record_table::RecordTable);

    table
        .expand()
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

/// The database name and nonzero version identify its files.
///
/// ```ignore
/// // Also declares `AppDatabaseRead` and `AppDatabaseWrite`, with a field for each table.
/// database! {
///     pub AppDatabase<1> {
///         humans: Humans<1>,
///         humans_indexed: HumansIndexed<1>,
///     }
/// }
/// ```
#[proc_macro]
pub fn database(input: TokenStream) -> TokenStream {
    let database = parse_macro_input!(input as database::Database);

    database
        .expand()
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

#[proc_macro_derive(RkyvAdmitted, attributes(rkyv, holobase))]
pub fn derive_rkyv_admitted(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    Error::new_spanned(
        &input.ident,
        "`#[derive(RkyvAdmitted)]` has been retired because it cannot prove a separately \
         implemented archived graph; use `#[holobase]`, or write an explicit `impl \
         RkyvAdmitted` after auditing the complete archived graph",
    )
    .into_compile_error()
    .into()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Structural,
    Newtype,
}

impl Mode {
    fn name(self) -> &'static str {
        match self {
            Self::Structural => "structural",
            Self::Newtype => "newtype",
        }
    }
}

fn parse_mode(args: TokenStream2) -> Result<Mode, Error> {
    let parser = Punctuated::<syn::Meta, Token![,]>::parse_terminated;
    let arguments = parser.parse2(args)?;
    if arguments.trailing_punct() {
        return Err(Error::new_spanned(
            arguments,
            "trailing punctuation is not accepted in `#[holobase(...)]`",
        ));
    }

    let mut resolved: Option<Mode> = None;

    for argument in arguments {
        let Some(identifier) = (match &argument {
            syn::Meta::Path(path) => path.get_ident(),
            syn::Meta::List(_) | syn::Meta::NameValue(_) => None,
        }) else {
            return Err(Error::new_spanned(
                argument,
                "unknown `holobase` key or option syntax; write plain `#[holobase]` or \
                 `#[holobase(newtype)]`",
            ));
        };

        let mode = match identifier.unraw().to_string().as_str() {
            "structural" => Mode::Structural,
            "newtype" => Mode::Newtype,
            _ => {
                return Err(Error::new_spanned(
                    argument,
                    "unknown `holobase` mode; write plain `#[holobase]` or `#[holobase(newtype)]`",
                ));
            }
        };

        if let Some(first) = resolved {
            let message = if first == mode {
                format!("duplicate `{}` mode", mode.name())
            } else {
                format!(
                    "conflicting `holobase` modes: `{}` and `{}`",
                    first.name(),
                    mode.name()
                )
            };
            return Err(Error::new_spanned(argument, message));
        }
        resolved = Some(mode);
    }

    Ok(resolved.unwrap_or(Mode::Structural))
}

fn item_with_error(input: &DeriveInput, error: Error) -> TokenStream2 {
    let mut cleaned = input.clone();
    clean_failed_item(&mut cleaned);
    let error = error.into_compile_error();

    quote! {
        #cleaned
        #error
    }
}

fn keep_failed_item_attribute(attribute: &syn::Attribute) -> bool {
    !["holobase", "cfg", "cfg_attr", "rkyv"]
        .into_iter()
        .any(|name| path_is_unraw_ident(attribute.path(), name))
}

fn clean_failed_item(input: &mut DeriveInput) {
    input.attrs.retain(keep_failed_item_attribute);

    let clean_fields = |fields: &mut Fields| {
        for field in fields {
            field.attrs.retain(keep_failed_item_attribute);
        }
    };

    match &mut input.data {
        Data::Struct(data) => clean_fields(&mut data.fields),
        Data::Enum(data) => {
            for variant in &mut data.variants {
                variant.attrs.retain(keep_failed_item_attribute);
                clean_fields(&mut variant.fields);
            }
        }
        Data::Union(data) => {
            for field in &mut data.fields.named {
                field.attrs.retain(keep_failed_item_attribute);
            }
        }
    }
}

fn reject_helpers(attributes: &[syn::Attribute], message: &'static str) -> Result<(), Error> {
    if let Some(attribute) = attributes
        .iter()
        .find(|attribute| path_is_unraw_ident(attribute.path(), "holobase"))
    {
        return Err(Error::new_spanned(attribute, message));
    }

    Ok(())
}

/// The types that rkyv's code for an enum has too. There they hide the user's.
fn hidden_names(data: &DataEnum) -> Vec<Ident> {
    let mut names = ["Tag", "Discriminant", "ArchivedTag"]
        .map(|name| format_ident!("{name}"))
        .to_vec();
    for variant in &data.variants {
        if !matches!(variant.fields, Fields::Unit) {
            names.push(format_ident!("Variant{}", variant.ident));
            names.push(format_ident!("ArchivedVariant{}", variant.ident));
        }
    }

    names
}

fn reject_hidden_types(tokens: TokenStream2, hidden: &[Ident]) -> Result<(), Error> {
    let mut after_colon = false;
    for token in tokens {
        match &token {
            TokenTree::Group(group) => reject_hidden_types(group.stream(), hidden)?,
            TokenTree::Ident(name) if !after_colon => {
                reject_hidden(name, hidden, &format!("write `self::{name}`"))?;
            }
            _ => {}
        }
        after_colon = matches!(&token, TokenTree::Punct(punct) if punct.as_char() == ':');
    }

    Ok(())
}

fn reject_hidden(name: &Ident, hidden: &[Ident], advice: &str) -> Result<(), Error> {
    if hidden.contains(&name.unraw()) {
        return Err(Error::new_spanned(
            name,
            format!("rkyv's code for an enum has its own `{name}`, which hides this one; {advice}"),
        ));
    }

    Ok(())
}

// ------------------------------------------------------------------------- //
// Top-level expansions
// ------------------------------------------------------------------------- //

fn expand_structural(input: &DeriveInput, runtime: &TokenStream2) -> Result<TokenStream2, Error> {
    validate_admitted_shape(input)?;
    validate_structural_shape(input)?;

    let name = &input.ident;
    let vis = &input.vis;
    let item = input;
    let rkyv = rkyv_path(runtime);
    let schema = match &input.data {
        Data::Struct(data) => struct_logical_schema(&data.fields, name, runtime),
        Data::Enum(data) => enum_logical_schema(data, name, runtime),
        Data::Union(_) => unreachable!("unions were rejected above"),
    };
    let admission = expand_admission_items(input, runtime)?;
    let orderable = expand_orderable_impl(input, runtime);
    let storable = expand_storable_impl(input, runtime);
    let view = expand_view(input, runtime);

    // The archived type of an enum named `Tag` would be hidden, so it gets another name.
    let archived = format_ident!("Archived{}", name);
    let other_name = format_ident!("__HolobaseArchived{}", name);
    let is_hidden =
        matches!(&input.data, Data::Enum(data) if hidden_names(data).contains(&archived));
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
    let only_field = match &input.data {
        Data::Struct(data) if data.fields.len() == 1 => {
            data.fields.members().zip(&data.fields).next()
        }
        _ => None,
    };
    let Some((member, field)) = only_field else {
        return Err(Error::new_spanned(
            &input.ident,
            "`#[holobase(newtype)]` takes a struct with exactly one field; write plain \
             `#[holobase]` for anything else",
        ));
    };
    reject_helpers(&input.attrs, "apply `#[holobase]` only once")?;
    reject_helpers(&field.attrs, "a newtype field takes no helper")?;
    validate_admitted_shape(input)?;

    let name = &input.ident;
    let inner = &field.ty;
    let rkyv = rkyv_path(runtime);
    let admission = expand_admission_items(input, runtime)?;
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

// ------------------------------------------------------------------------- //
// Admission items: STRUCTURE_CHECK + eager witness
// ------------------------------------------------------------------------- //

fn expand_admission_items(
    input: &DeriveInput,
    runtime: &TokenStream2,
) -> Result<TokenStream2, Error> {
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

// ------------------------------------------------------------------------- //
// Logical schema construction
// ------------------------------------------------------------------------- //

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

fn field_name(field: &syn::Field, runtime: &TokenStream2) -> TokenStream2 {
    let name = field.ident.as_ref().expect("named field has an ident");
    type_level_name(name, runtime)
}

fn type_level_name(name: &Ident, runtime: &TokenStream2) -> TokenStream2 {
    let name = name.unraw().to_string();
    quote!(#runtime::__private::tstr::TS!(#name))
}

// ------------------------------------------------------------------------- //
// Storable implementations
// ------------------------------------------------------------------------- //

// The signatures spell out the associated types, because `Self::View` could also
// mean a variant with that name.
fn expand_storable_impl(input: &DeriveInput, runtime: &TokenStream2) -> TokenStream2 {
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
fn expand_view(input: &DeriveInput, runtime: &TokenStream2) -> Option<TokenStream2> {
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
        let field_name = field_name(field, runtime);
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

// ------------------------------------------------------------------------- //
// Comparison implementations
// ------------------------------------------------------------------------- //

fn expand_orderable_impl(input: &DeriveInput, runtime: &TokenStream2) -> TokenStream2 {
    let name = &input.ident;
    let rkyv = rkyv_path(runtime);
    let (cmp_archived, cmp_key_part) = match &input.data {
        Data::Struct(data) => {
            let compare = |function: TokenStream2| {
                comparison_chain(data.fields.iter().enumerate().map(|(position, field)| {
                    let name = field_name(field, runtime);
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

// ------------------------------------------------------------------------- //
// Member collection and validation
// ------------------------------------------------------------------------- //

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

fn reject_borrowed(ty: &Type) -> Result<(), Error> {
    match ty {
        Type::Reference(_) => Err(Error::new_spanned(
            ty,
            "holobase cannot store a reference. Use an owned type such as `String` for `&str` \
             or `Vec<T>` for `&[T]`",
        )),
        Type::Group(group) => reject_borrowed(&group.elem),
        Type::Paren(paren) => reject_borrowed(&paren.elem),
        Type::Array(array) => reject_borrowed(&array.elem),
        Type::Tuple(tuple) => tuple.elems.iter().try_for_each(reject_borrowed),
        // Generic arguments need not be stored, as in PhantomData<&'static str>.
        _ => Ok(()),
    }
}

fn validate_admitted_shape(input: &DeriveInput) -> Result<(), Error> {
    validate_common_shape(input)?;
    reject_rkyv_type_generics(input)?;
    reject_rkyv_const_generics(input)?;
    reject_enum_tag_layout(input)?;
    reject_admitted_representation(input)?;
    Ok(())
}

fn validate_common_shape(input: &DeriveInput) -> Result<(), Error> {
    reject_unions(input)?;
    reject_lifetimes(input)?;
    reject_conditional_compilation(input)?;
    reject_custom_rkyv_attrs(input)?;
    Ok(())
}

fn reject_unions(input: &DeriveInput) -> Result<(), Error> {
    if matches!(input.data, Data::Union(_)) {
        return Err(Error::new_spanned(
            &input.ident,
            "holobase does not support unions",
        ));
    }

    Ok(())
}

/// Refuses what `FieldSchema` and `VariantSchema` cannot describe yet.
fn validate_structural_shape(input: &DeriveInput) -> Result<(), Error> {
    reject_helpers(&input.attrs, "apply `#[holobase]` only once")?;
    match &input.data {
        Data::Struct(data) => {
            for field in &data.fields {
                reject_helpers(
                    &field.attrs,
                    "fields compare in declaration order and take no helper; `unique` and \
                     `many` belong in the table's `indexes(..)`",
                )?;
            }
            if matches!(data.fields, Fields::Unnamed(_)) {
                return Err(Error::new_spanned(
                    &data.fields,
                    "tuple structs are not supported yet; give the fields names, or write \
                     `#[holobase(newtype)]` for a single field",
                ));
            }
        }
        Data::Enum(data) => {
            if data.variants.is_empty() {
                return Err(Error::new_spanned(
                    &input.ident,
                    "an enum without variants has no value to store",
                ));
            }
            if let Some(variant) = data.variants.iter().nth(usize::from(u8::MAX) + 1) {
                return Err(Error::new_spanned(
                    &variant.ident,
                    "holobase enums support at most 256 variants because the stored tag is one byte",
                ));
            }
            let hidden = hidden_names(data);
            if input.ident.unraw().to_string().starts_with("Archived") {
                reject_hidden(&input.ident, &hidden, "rename it")?;
            }
            for variant in &data.variants {
                reject_helpers(
                    &variant.attrs,
                    "variants compare in declaration order and take no helper",
                )?;
                for field in &variant.fields {
                    reject_helpers(&field.attrs, "a variant's fields take no helper")?;
                    reject_hidden_types(field.ty.to_token_stream(), &hidden)?;
                }
                let message = match &variant.fields {
                    Fields::Named(_) => {
                        "variants with named fields are not supported yet; let the variant hold \
                         a `#[holobase]` struct"
                    }
                    Fields::Unnamed(fields) if fields.unnamed.len() > 12 => {
                        "variants with more than 12 fields are not supported yet; let the \
                         variant hold a `#[holobase]` struct"
                    }
                    Fields::Unnamed(_) | Fields::Unit => continue,
                };
                return Err(Error::new_spanned(variant, message));
            }
        }
        Data::Union(_) => {}
    }

    Ok(())
}

fn reject_lifetimes(input: &DeriveInput) -> Result<(), Error> {
    if let Some(lifetime) = input.generics.lifetimes().next() {
        return Err(Error::new_spanned(
            lifetime,
            "holobase payloads with lifetime parameters are not supported",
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

fn reject_conditional_compilation(input: &DeriveInput) -> Result<(), Error> {
    if let Some(attribute) = conditional_attribute(&input.attrs) {
        return Err(Error::new_spanned(
            attribute,
            "conditional attributes on the annotated item are not supported; gate the complete \
             macro invocation from an enclosing item",
        ));
    }

    let reject_fields = |fields: &Fields| {
        for field in fields {
            if let Some(attribute) = conditional_attribute(&field.attrs) {
                return Err(Error::new_spanned(
                    attribute,
                    "conditional members are not supported because the generated schema and \
                     archived implementation must describe exactly the same compiled shape",
                ));
            }
        }

        Ok(())
    };

    match &input.data {
        Data::Struct(data) => reject_fields(&data.fields)?,
        Data::Enum(data) => {
            for variant in &data.variants {
                if let Some(attribute) = conditional_attribute(&variant.attrs) {
                    return Err(Error::new_spanned(
                        attribute,
                        "conditional members are not supported because the generated schema and \
                         archived implementation must describe exactly the same compiled shape",
                    ));
                }
                reject_fields(&variant.fields)?;
            }
        }
        Data::Union(_) => {}
    }

    Ok(())
}

fn conditional_attribute(attrs: &[syn::Attribute]) -> Option<&syn::Attribute> {
    attrs.iter().find(|attribute| {
        path_is_unraw_ident(attribute.path(), "cfg")
            || path_is_unraw_ident(attribute.path(), "cfg_attr")
    })
}

/// Reads the attributes in front of a database, a table or an index. Conditions are
/// refused, because an index that is switched off would lose its function and still be
/// stored.
fn table_attributes(input: syn::parse::ParseStream<'_>) -> Result<Vec<syn::Attribute>, Error> {
    let attributes = input.call(syn::Attribute::parse_outer)?;
    if let Some(attribute) = conditional_attribute(&attributes) {
        return Err(Error::new_spanned(
            attribute,
            "conditional attributes are not supported here; put `#[cfg]` in front of the whole \
             macro",
        ));
    }

    Ok(attributes)
}

fn reject_enum_tag_layout(input: &DeriveInput) -> Result<(), Error> {
    let Data::Enum(data) = &input.data else {
        return Ok(());
    };

    if let Some((_, discriminant)) = data
        .variants
        .iter()
        .find_map(|variant| variant.discriminant.as_ref())
    {
        return Err(Error::new_spanned(
            discriminant,
            "explicit enum discriminants are not supported: enum tag representation is part of \
             the archived format but is not yet represented in schema identity",
        ));
    }

    Ok(())
}

fn reject_admitted_representation(input: &DeriveInput) -> Result<(), Error> {
    for attr in &input.attrs {
        if !path_is_unraw_ident(attr.path(), "repr") {
            continue;
        }

        if matches!(input.data, Data::Enum(_)) {
            return Err(Error::new_spanned(
                attr,
                "enum `repr` attributes are not supported: enum tag representation is part of \
                 the archived format but is not yet represented in schema identity",
            ));
        }

        attr.parse_nested_meta(|meta| {
            if path_is_unraw_ident(&meta.path, "align") {
                return Err(
                    meta.error("#[repr(align(...))] is not supported on holobase rkyv payloads")
                );
            }
            if path_is_unraw_ident(&meta.path, "packed") {
                return Err(meta.error(
                    "#[repr(packed)] is not supported because generated archived comparisons \
                     require aligned field references",
                ));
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
        if path_is_unraw_ident(attr.path(), "rkyv") {
            return Err(Error::new_spanned(
                attr,
                "custom `#[rkyv(...)]` attributes are not supported on holobase payloads",
            ));
        }
    }
    Ok(())
}

// ------------------------------------------------------------------------- //
// Emitted crate paths
// ------------------------------------------------------------------------- //

fn resolve_runtime_path() -> Result<TokenStream2, Error> {
    match crate_name("holobase") {
        Ok(FoundCrate::Itself) => Ok(quote!(::holobase)),
        Ok(FoundCrate::Name(name)) => {
            let name = name.replace('-', "_");
            let path = syn::parse_str::<syn::Path>(&format!("::{name}"))
                .or_else(|_| syn::parse_str::<syn::Path>(&format!("::r#{name}")))
                .map_err(|_| {
                    Error::new(
                        proc_macro2::Span::call_site(),
                        format!(
                            "the resolved holobase dependency key `{name}` cannot be used as a \
                             Rust crate path"
                        ),
                    )
                })?;
            Ok(quote!(#path))
        }
        Err(_) => Err(Error::new(
            proc_macro2::Span::call_site(),
            "could not resolve the `holobase` runtime crate; add `holobase` as a direct \
             dependency (the Cargo dependency key may be renamed)",
        )),
    }
}

fn rkyv_path(runtime: &TokenStream2) -> TokenStream2 {
    quote!(#runtime::__private::rkyv)
}
