use super::*;
use proc_macro2::TokenTree;
use syn::parse::Parser;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Structural,
    Newtype,
}

pub struct Version(pub syn::LitInt);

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

impl Mode {
    pub fn parse(args: TokenStream2) -> Result<Self, Error> {
        let parser = Punctuated::<syn::Meta, Token![,]>::parse_terminated;
        let arguments = parser.parse2(args)?;
        if arguments.trailing_punct() {
            return Err(Error::new_spanned(
                arguments,
                "trailing punctuation is not accepted in `#[holobase(...)]`",
            ));
        }

        let mut resolved: Option<Self> = None;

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
                "structural" => Self::Structural,
                "newtype" => Self::Newtype,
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

        Ok(resolved.unwrap_or(Self::Structural))
    }

    fn name(self) -> &'static str {
        match self {
            Self::Structural => "structural",
            Self::Newtype => "newtype",
        }
    }
}

pub fn item_with_error(input: &DeriveInput, error: Error) -> TokenStream2 {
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

/// Reads the attributes in front of a database, a table or an index. Conditions are
/// refused, because an index that is switched off would lose its function and still be
/// stored.
pub fn table_attributes(input: syn::parse::ParseStream<'_>) -> Result<Vec<syn::Attribute>, Error> {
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

// ------------------------------------------------------------------------- //
// Member collection and validation
// ------------------------------------------------------------------------- //

/// Refuses what `FieldSchema` and `VariantSchema` cannot describe yet.
pub fn validate_structural_shape(input: &DeriveInput) -> Result<(), Error> {
    validate_admitted_shape(input)?;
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

pub fn validate_newtype_shape(input: &DeriveInput) -> Result<(syn::Member, &Type), Error> {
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

    Ok((member, &field.ty))
}

pub fn reject_borrowed(ty: &Type) -> Result<(), Error> {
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
pub fn hidden_names(data: &DataEnum) -> Vec<Ident> {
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

fn path_is_unraw_ident(path: &syn::Path, expected: &str) -> bool {
    path.get_ident()
        .is_some_and(|identifier| identifier.unraw() == expected)
}
