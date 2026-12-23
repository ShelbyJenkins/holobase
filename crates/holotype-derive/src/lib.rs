//! holotype-derive - storage and structural ordering macros
//! =========================================================
//!
//! `#[holotype]` derives rkyv storage, admission, `Storable`, and archived-field
//! comparison for a logical root. Fields and enum variants compare ascending in
//! resolved local order, defaulting to declaration order. A
//! `#[holotype(<position>)]` helper selects one position in an exhaustive local
//! permutation.
//!
//! `#[holotype(payload)]` keeps a field in storage and admission while omitting
//! it from comparison. The logical schema retains the field and marks its
//! occurrence as payload. A payload field does not need to participate in
//! recursive ordering. The macro consumes both helper forms before emitting
//! rkyv derives.
//!
//! `#[holotype(admitted)]` derives the controlled rkyv shape and admission
//! contract for a nested type without making it a standalone stored root.
//!
//! `#[holotype(newtype)]` defines a nominal transparent storage wrapper around
//! one existing owned `Storable` root. Its schema includes the wrapper's
//! definition-qualified name, while encoding and root comparison delegate to
//! the inner root.
//! Nominal newtypes must be declared at module scope because `module_path!()`
//! deliberately has no function or block component.
//!

mod record_table;

use proc_macro::TokenStream;
use proc_macro_crate::{FoundCrate, crate_name};
use proc_macro2::TokenStream as TokenStream2;
use quote::{ToTokens, format_ident, quote, quote_spanned};
use std::collections::HashSet;
use syn::{
    Data, DataEnum, DataStruct, DeriveInput, Error, Fields, Ident, Token, Type, ext::IdentExt,
    fold::Fold, parse::Parser, parse_macro_input, punctuated::Punctuated, spanned::Spanned,
};

fn path_is_unraw_ident(path: &syn::Path, expected: &str) -> bool {
    path.get_ident()
        .is_some_and(|identifier| identifier.unraw() == expected)
}

#[proc_macro_attribute]
pub fn holotype(args: TokenStream, item: TokenStream) -> TokenStream {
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

    let mut expanded_input = input.clone();
    let expansion = match mode {
        Mode::Structural => ResolvedOrdering::take(&mut expanded_input)
            .and_then(|ordering| expand_structural(&expanded_input, &ordering, &runtime)),
        Mode::Admitted => reject_helpers(
            &expanded_input,
            "`#[holotype(admitted)]` describes the complete archived shape and does not accept \
             ordering or payload helpers",
        )
        .and_then(|()| expand_admitted(&expanded_input, &runtime)),
        Mode::Newtype => reject_helpers(
            &expanded_input,
            "`#[holotype(newtype)]` delegates schema and ordering and does not accept helpers",
        )
        .and_then(|()| expand_newtype(&expanded_input, &runtime)),
    };

    match expansion {
        Ok(expansion) => expansion.into(),
        Err(error) => item_with_error(&input, error).into(),
    }
}

/// Declares a table by its key, record, name and version, and its indexes.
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

#[proc_macro_derive(RkyvAdmitted, attributes(rkyv, holotype))]
pub fn derive_rkyv_admitted(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    Error::new_spanned(
        &input.ident,
        "`#[derive(RkyvAdmitted)]` has been retired because it cannot prove a separately \
         implemented archived graph; use `#[holotype(admitted)]`, or write an explicit `impl \
         RkyvAdmitted` after auditing the complete archived graph",
    )
    .into_compile_error()
    .into()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Structural,
    Admitted,
    Newtype,
}

impl Mode {
    fn name(self) -> &'static str {
        match self {
            Self::Structural => "structural",
            Self::Admitted => "admitted",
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
            "trailing punctuation is not accepted in `#[holotype(...)]`",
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
                "unknown `holotype` key or option syntax; expected one bare mode: `structural`, \
                 `admitted`, or `newtype`",
            ));
        };

        let mode = match identifier.unraw().to_string().as_str() {
            "structural" => Mode::Structural,
            "admitted" => Mode::Admitted,
            "newtype" => Mode::Newtype,
            _ => {
                return Err(Error::new_spanned(
                    argument,
                    "unknown `holotype` mode; expected `structural`, `admitted`, or `newtype`",
                ));
            }
        };

        if let Some(first) = resolved {
            let message = if first == mode {
                format!("duplicate `{}` mode", mode.name())
            } else {
                format!(
                    "conflicting `holotype` modes: `{}` and `{}`",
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
    !["holotype", "cfg", "cfg_attr", "rkyv"]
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

#[derive(Clone, Copy)]
enum HelperKind {
    Payload,
    Position,
    Unknown,
}

fn helper_kind(attribute: &syn::Attribute) -> HelperKind {
    let Ok(arguments) =
        attribute.parse_args_with(Punctuated::<syn::Expr, Token![,]>::parse_terminated)
    else {
        return HelperKind::Unknown;
    };
    if arguments.len() != 1 || arguments.trailing_punct() {
        return HelperKind::Unknown;
    }

    match arguments.first() {
        Some(syn::Expr::Path(path))
            if path.qself.is_none() && path_is_unraw_ident(&path.path, "payload") =>
        {
            HelperKind::Payload
        }
        Some(syn::Expr::Lit(syn::ExprLit {
            lit: syn::Lit::Int(literal),
            ..
        })) if literal.suffix().is_empty() && literal.base10_parse::<u64>().is_ok() => {
            HelperKind::Position
        }
        _ => HelperKind::Unknown,
    }
}

#[derive(Clone, Copy)]
enum ChildKind {
    Field,
    Variant,
}

struct ResolvedChild {
    declaration_index: usize,
    position: Option<(u64, proc_macro2::Span)>,
    payload: Option<proc_macro2::Span>,
    span: proc_macro2::Span,
}

impl ResolvedChild {
    fn take_field(declaration_index: usize, field: &mut syn::Field) -> Result<Self, Error> {
        let span = field.span();
        Self::take(&mut field.attrs, declaration_index, span, ChildKind::Field)
    }

    fn take_variant(declaration_index: usize, variant: &mut syn::Variant) -> Result<Self, Error> {
        let span = variant.span();
        Self::take(
            &mut variant.attrs,
            declaration_index,
            span,
            ChildKind::Variant,
        )
    }

    fn take(
        attributes: &mut Vec<syn::Attribute>,
        declaration_index: usize,
        span: proc_macro2::Span,
        kind: ChildKind,
    ) -> Result<Self, Error> {
        let mut child = Self {
            declaration_index,
            position: None,
            payload: None,
            span,
        };
        let mut retained = Vec::with_capacity(attributes.len());

        for attribute in core::mem::take(attributes) {
            if !path_is_unraw_ident(attribute.path(), "holotype") {
                retained.push(attribute);
                continue;
            }

            let syntax_message = match kind {
                ChildKind::Field => {
                    "field helper must be `#[holotype(payload)]` or `#[holotype(<position>)]`"
                }
                ChildKind::Variant => "enum variant helper must be `#[holotype(<position>)]`",
            };
            if !matches!(&attribute.meta, syn::Meta::List(_)) {
                return Err(Error::new_spanned(attribute, syntax_message));
            }

            let arguments = match attribute
                .parse_args_with(Punctuated::<syn::Expr, Token![,]>::parse_terminated)
            {
                Ok(arguments) => arguments,
                Err(_) => return Err(Error::new_spanned(attribute, syntax_message)),
            };
            if arguments.is_empty() || arguments.trailing_punct() {
                return Err(Error::new_spanned(attribute, syntax_message));
            }

            for argument in arguments {
                match &argument {
                    syn::Expr::Lit(syn::ExprLit {
                        lit: syn::Lit::Int(literal),
                        ..
                    }) => {
                        let position = if literal.suffix().is_empty() {
                            literal.base10_parse::<u64>().ok()
                        } else {
                            None
                        };
                        let Some(position) = position else {
                            return Err(Error::new(
                                literal.span(),
                                "ordering positions must be unsuffixed nonnegative integer \
                                 literals representable as `u64`",
                            ));
                        };

                        if let Some((_, first_span)) = child.position {
                            let mut error = Error::new(
                                literal.span(),
                                "duplicate ordering position on this child",
                            );
                            error.combine(Error::new(
                                first_span,
                                "the first ordering position was specified here",
                            ));
                            return Err(error);
                        }

                        child.position = Some((position, literal.span()));
                    }
                    syn::Expr::Path(path)
                        if path.qself.is_none() && path_is_unraw_ident(&path.path, "payload") =>
                    {
                        if matches!(kind, ChildKind::Variant) {
                            return Err(Error::new_spanned(
                                argument,
                                "`payload` applies to fields, not enum variants",
                            ));
                        }
                        if let Some(first_span) = child.payload {
                            let mut error =
                                Error::new_spanned(&argument, "duplicate `payload` on this field");
                            error.combine(Error::new(
                                first_span,
                                "the first `payload` was specified here",
                            ));
                            return Err(error);
                        }

                        child.payload = Some(argument.span());
                    }
                    syn::Expr::Lit(_)
                    | syn::Expr::Unary(_)
                    | syn::Expr::Binary(_)
                    | syn::Expr::Paren(_) => {
                        return Err(Error::new_spanned(
                            argument,
                            "ordering positions must be unsuffixed nonnegative integer literals \
                             representable as `u64`",
                        ));
                    }
                    _ => {
                        let message = match kind {
                            ChildKind::Field => {
                                "field helpers accept `payload` or an integer position"
                            }
                            ChildKind::Variant => {
                                "enum variant helpers accept only an integer position"
                            }
                        };
                        return Err(Error::new_spanned(argument, message));
                    }
                }
            }
        }

        *attributes = retained;

        if let (Some((_, position_span)), Some(payload_span)) = (child.position, child.payload) {
            let mut error = Error::new(
                payload_span,
                "`payload` fields are stored but are not part of ordering and cannot also be \
                 positioned",
            );
            error.combine(Error::new(
                position_span,
                "the ordering position was specified here",
            ));
            return Err(error);
        }

        debug_assert!(
            attributes
                .iter()
                .all(|attribute| !path_is_unraw_ident(attribute.path(), "holotype")),
            "resolved children must not retain #[holotype(...)] helpers"
        );

        Ok(child)
    }
}

struct ResolvedGroup {
    children: Vec<ResolvedChild>,
    comparison_order: Vec<usize>,
    position_by_declaration: Option<Vec<Option<u64>>>,
    has_non_default_order: bool,
}

impl ResolvedGroup {
    fn fields(fields: &mut Fields) -> Result<Self, Error> {
        let children = fields
            .iter_mut()
            .enumerate()
            .map(|(index, field)| ResolvedChild::take_field(index, field))
            .collect::<Result<Vec<_>, _>>()?;
        Self::resolve(children, ChildKind::Field)
    }

    fn variants(variants: &mut Punctuated<syn::Variant, Token![,]>) -> Result<Self, Error> {
        let children = variants
            .iter_mut()
            .enumerate()
            .map(|(index, variant)| ResolvedChild::take_variant(index, variant))
            .collect::<Result<Vec<_>, _>>()?;
        Self::resolve(children, ChildKind::Variant)
    }

    fn resolve(children: Vec<ResolvedChild>, kind: ChildKind) -> Result<Self, Error> {
        let default_order = children
            .iter()
            .filter(|child| child.payload.is_none())
            .map(|child| child.declaration_index)
            .collect::<Vec<_>>();
        let explicit = children
            .iter()
            .filter(|child| child.payload.is_none())
            .any(|child| child.position.is_some());

        let comparison_order = if explicit {
            if let Some(child) = children
                .iter()
                .find(|child| child.payload.is_none() && child.position.is_none())
            {
                let message = match kind {
                    ChildKind::Field => {
                        "once one field in this group has a position, every ordering field must \
                         have one"
                    }
                    ChildKind::Variant => {
                        "once one variant has a position, every variant must have one"
                    }
                };
                return Err(Error::new(child.span, message));
            }

            let participating_count = default_order.len();
            let participating_count_u64 = u64::try_from(participating_count)
                .expect("a Rust source item cannot contain more than u64::MAX children");
            let mut positions = vec![None; participating_count];
            for child in children.iter().filter(|child| child.payload.is_none()) {
                let (position, position_span) = child
                    .position
                    .expect("explicit participating children have a position");
                if position >= participating_count_u64 {
                    return Err(Error::new(
                        position_span,
                        "ordering positions must be a unique permutation of 0..N",
                    ));
                }
                let position_index = usize::try_from(position)
                    .expect("a validated local position is representable as usize");
                if let Some((_, first_span)) = positions[position_index] {
                    let mut error = Error::new(
                        position_span,
                        format!(
                            "ordering positions must be a unique permutation of 0..N; position \
                             {position} is duplicated"
                        ),
                    );
                    error.combine(Error::new(
                        first_span,
                        "the first ordering position was specified here",
                    ));
                    return Err(error);
                }
                positions[position_index] = Some((child.declaration_index, position_span));
            }

            positions
                .into_iter()
                .map(|position| {
                    position
                        .expect("complete unique in-range positions fill every slot")
                        .0
                })
                .collect()
        } else {
            default_order.clone()
        };

        let has_non_default_order = comparison_order != default_order;
        let position_by_declaration = has_non_default_order.then(|| {
            let mut positions = vec![None; children.len()];
            for (position, declaration_index) in comparison_order.iter().copied().enumerate() {
                positions[declaration_index] = Some(
                    u64::try_from(position)
                        .expect("a Rust source item cannot contain more than u64::MAX children"),
                );
            }
            positions
        });
        let group = Self {
            children,
            comparison_order,
            position_by_declaration,
            has_non_default_order,
        };
        group.debug_assert_resolved();
        Ok(group)
    }

    fn is_payload(&self, declaration_index: usize) -> bool {
        self.children[declaration_index].payload.is_some()
    }

    fn position(&self, declaration_index: usize) -> Option<u64> {
        self.position_by_declaration
            .as_ref()
            .and_then(|positions| positions[declaration_index])
    }

    fn debug_assert_resolved(&self) {
        debug_assert!(
            self.children
                .iter()
                .enumerate()
                .all(|(index, child)| child.declaration_index == index)
        );

        let default_order = self
            .children
            .iter()
            .filter(|child| child.payload.is_none())
            .map(|child| child.declaration_index)
            .collect::<Vec<_>>();
        debug_assert_eq!(
            self.has_non_default_order,
            self.comparison_order != default_order
        );
        let participating_count = u64::try_from(default_order.len()).unwrap_or(u64::MAX);

        let mut seen = vec![false; self.children.len()];
        for declaration_index in &self.comparison_order {
            debug_assert!(*declaration_index < self.children.len());
            debug_assert!(self.children[*declaration_index].payload.is_none());
            debug_assert!(!seen[*declaration_index]);
            seen[*declaration_index] = true;
        }
        debug_assert!(
            self.children
                .iter()
                .enumerate()
                .all(|(index, child)| seen[index] == child.payload.is_none())
        );
        for child in &self.children {
            debug_assert!(child.payload.is_none() || child.position.is_none());
            if let Some((position, _)) = child.position {
                debug_assert!(position < participating_count);
            }
        }
        debug_assert_eq!(
            self.has_non_default_order,
            self.position_by_declaration.is_some()
        );

        if let Some(positions) = &self.position_by_declaration {
            debug_assert_eq!(positions.len(), self.children.len());
            for (rank, declaration_index) in self.comparison_order.iter().copied().enumerate() {
                debug_assert_eq!(positions[declaration_index], u64::try_from(rank).ok());
            }
            for (index, child) in self.children.iter().enumerate() {
                debug_assert_eq!(positions[index].is_none(), child.payload.is_some());
            }
        }
    }
}

enum ResolvedOrdering {
    Struct(ResolvedGroup),
    Enum {
        variants: ResolvedGroup,
        fields: Vec<ResolvedGroup>,
    },
    Union,
}

impl ResolvedOrdering {
    fn take(input: &mut DeriveInput) -> Result<Self, Error> {
        if let Some(attribute) = input
            .attrs
            .iter()
            .find(|attribute| path_is_unraw_ident(attribute.path(), "holotype"))
        {
            let message = match helper_kind(attribute) {
                HelperKind::Payload => "`payload` applies to fields, not the item",
                HelperKind::Position => {
                    "ordering positions apply to fields and enum variants, not the item"
                }
                HelperKind::Unknown => {
                    "helper attributes apply to fields and enum variants, not the item"
                }
            };
            return Err(Error::new_spanned(attribute, message));
        }

        match &mut input.data {
            Data::Struct(data) => Ok(Self::Struct(ResolvedGroup::fields(&mut data.fields)?)),
            Data::Enum(data) => {
                let variants = ResolvedGroup::variants(&mut data.variants)?;
                let fields = data
                    .variants
                    .iter_mut()
                    .map(|variant| ResolvedGroup::fields(&mut variant.fields))
                    .collect::<Result<Vec<_>, _>>()?;
                debug_assert_eq!(fields.len(), variants.children.len());
                Ok(Self::Enum { variants, fields })
            }
            Data::Union(_) => Ok(Self::Union),
        }
    }
}

fn reject_helpers(input: &DeriveInput, message: &'static str) -> Result<(), Error> {
    let reject = |attributes: &[syn::Attribute]| {
        if let Some(attribute) = attributes
            .iter()
            .find(|attribute| path_is_unraw_ident(attribute.path(), "holotype"))
        {
            return Err(Error::new_spanned(attribute, message));
        }

        Ok(())
    };

    reject(&input.attrs)?;

    match &input.data {
        Data::Struct(data) => {
            for field in &data.fields {
                reject(&field.attrs)?;
            }
        }
        Data::Enum(data) => {
            for variant in &data.variants {
                reject(&variant.attrs)?;
                for field in &variant.fields {
                    reject(&field.attrs)?;
                }
            }
        }
        Data::Union(data) => {
            for field in &data.fields.named {
                reject(&field.attrs)?;
            }
        }
    }

    Ok(())
}

// ------------------------------------------------------------------------- //
// Top-level expansions
// ------------------------------------------------------------------------- //

fn expand_structural(
    input: &DeriveInput,
    ordering: &ResolvedOrdering,
    runtime: &TokenStream2,
) -> Result<TokenStream2, Error> {
    validate_admitted_shape(input)?;

    let item = input;
    let rkyv = rkyv_path(runtime);
    let admission = expand_admission_items(input, Some(ordering), runtime)?;
    let archived_ord = expand_archived_ord_impl(input, ordering, runtime)?;
    let storable = expand_storable_impl(input, runtime);

    Ok(quote! {
        #[derive(#rkyv::Archive, #rkyv::Serialize, #rkyv::Deserialize)]
        #[rkyv(crate = #rkyv)]
        #item

        #admission

        #archived_ord

        #storable
    })
}

fn expand_admitted(input: &DeriveInput, runtime: &TokenStream2) -> Result<TokenStream2, Error> {
    validate_admitted_shape(input)?;

    let item = input;
    let rkyv = rkyv_path(runtime);
    let admission = expand_admission_items(input, None, runtime)?;

    Ok(quote! {
        #[derive(#rkyv::Archive, #rkyv::Serialize, #rkyv::Deserialize)]
        #[rkyv(crate = #rkyv)]
        #item

        #admission
    })
}

fn expand_newtype(input: &DeriveInput, runtime: &TokenStream2) -> Result<TokenStream2, Error> {
    validate_newtype_shape(input)?;

    let name = &input.ident;
    let item = input;
    let storable = expand_newtype_storable_impl(input, runtime)?;

    // `module_path!()` omits function scopes. Requiring the emitted item to be
    // the same type as `self::Name` makes direct function-local wrappers fail
    // closed instead of receiving an ambiguous nominal identity.
    Ok(quote! {
        #item

        const _: () = {
            let _: ::core::marker::PhantomData<self::#name> =
                ::core::marker::PhantomData::<#name>;
        };

        #storable
    })
}

// ------------------------------------------------------------------------- //
// Admission items: SCHEMA + STRUCTURE_CHECK + eager witnesses
// ------------------------------------------------------------------------- //

fn expand_admission_items(
    input: &DeriveInput,
    ordering: Option<&ResolvedOrdering>,
    runtime: &TokenStream2,
) -> Result<TokenStream2, Error> {
    let name = &input.ident;
    let schema = logical_schema_tokens(input, ordering, runtime)?;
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
            const _: () = #runtime::logical::assert_archived_size_sum::<#name>(
                0 #( + #sizes )*
            );
        }
    } else {
        TokenStream2::new()
    };

    Ok(quote! {
        #[allow(non_local_definitions)]
        impl #runtime::logical::RkyvAdmitted for #name {
            const SCHEMA: &'static #runtime::__private::Schema = #schema;

            const STRUCTURE_CHECK: () = #structure_check;
        }

        const _: () = <#name as #runtime::logical::RkyvAdmitted>::SCHEMA.validate();
        const _: () = #runtime::logical::assert_admitted::<#name>();

        #size_sum
    })
}

fn structure_check_tokens(member_types: &[Type], runtime: &TokenStream2) -> TokenStream2 {
    let checks = member_types.iter().map(|ty| {
        quote_spanned! {ty.span()=>
            #runtime::logical::assert_admitted::<#ty>();
        }
    });

    quote! {
        {
            #( #checks )*
        }
    }
}

// ------------------------------------------------------------------------- //
// Logical schema construction
// ------------------------------------------------------------------------- //

fn logical_schema_tokens(
    input: &DeriveInput,
    ordering: Option<&ResolvedOrdering>,
    runtime: &TokenStream2,
) -> Result<TokenStream2, Error> {
    let item_name = &input.ident;
    match &input.data {
        Data::Struct(data) => {
            let ordering = match ordering {
                Some(ResolvedOrdering::Struct(ordering)) => Some(ordering),
                None => None,
                _ => unreachable!("resolved ordering shape matches the source item"),
            };
            Ok(struct_logical_schema(
                &data.fields,
                ordering,
                item_name,
                runtime,
            ))
        }
        Data::Enum(data) => {
            let (variant_ordering, field_ordering) = match ordering {
                Some(ResolvedOrdering::Enum { variants, fields }) => {
                    (Some(variants), Some(fields.as_slice()))
                }
                None => (None, None),
                _ => unreachable!("resolved ordering shape matches the source item"),
            };
            let variants = data.variants.iter().enumerate().map(|(index, variant)| {
                let name = variant.ident.unraw().to_string();
                let fields = field_ordering.and_then(|fields| fields.get(index));
                let schema = variant_logical_schema(&variant.fields, fields, item_name, runtime);
                let schema = if let Some(position) =
                    variant_ordering.and_then(|ordering| ordering.position(index))
                {
                    quote! {
                        &#runtime::__private::Schema::Order(#position, #schema)
                    }
                } else {
                    schema
                };
                quote! {
                    const {
                        match #runtime::__private::SchemaEntry::try_new(#name, #schema) {
                            ::core::result::Result::Ok(entry) => entry,
                            ::core::result::Result::Err(_) => {
                                ::core::panic!("generated schema entry name must be valid")
                            }
                        }
                    }
                }
            });

            Ok(quote! {
                &#runtime::__private::Schema::Variants(&[ #( #variants ),* ])
            })
        }
        Data::Union(_) => Err(Error::new(
            union_span(&input.data),
            "holotype does not support unions",
        )),
    }
}

fn struct_logical_schema(
    fields: &Fields,
    ordering: Option<&ResolvedGroup>,
    item_name: &Ident,
    runtime: &TokenStream2,
) -> TokenStream2 {
    debug_assert!(ordering.is_none_or(|ordering| ordering.children.len() == fields.len()));

    match fields {
        Fields::Named(named) => {
            let entries = named.named.iter().enumerate().map(|(index, field)| {
                let name = field
                    .ident
                    .as_ref()
                    .expect("named field has an ident")
                    .unraw()
                    .to_string();
                let payload = ordering.is_some_and(|ordering| ordering.is_payload(index));
                let position = ordering.and_then(|ordering| ordering.position(index));
                let schema = field_logical_schema(field, payload, position, item_name, runtime);
                quote! {
                    const {
                        match #runtime::__private::SchemaEntry::try_new(#name, #schema) {
                            ::core::result::Result::Ok(entry) => entry,
                            ::core::result::Result::Err(_) => {
                                ::core::panic!("generated schema entry name must be valid")
                            }
                        }
                    }
                }
            });
            quote! {
                &#runtime::__private::Schema::Fields(&[ #( #entries ),* ])
            }
        }
        Fields::Unnamed(unnamed) => {
            let entries = unnamed.unnamed.iter().enumerate().map(|(index, field)| {
                let payload = ordering.is_some_and(|ordering| ordering.is_payload(index));
                let position = ordering.and_then(|ordering| ordering.position(index));
                field_logical_schema(field, payload, position, item_name, runtime)
            });
            quote! {
                &#runtime::__private::Schema::Tuple(&[ #( #entries ),* ])
            }
        }
        Fields::Unit => quote! {
            &#runtime::__private::Schema::Fields(&[])
        },
    }
}

fn field_logical_schema(
    field: &syn::Field,
    payload: bool,
    position: Option<u64>,
    item_name: &Ident,
    runtime: &TokenStream2,
) -> TokenStream2 {
    debug_assert!(!payload || position.is_none());
    let ty = rewrite_self_type(&field.ty, item_name);
    let schema = quote! {
        <#ty as #runtime::logical::RkyvAdmitted>::SCHEMA
    };

    if payload {
        quote! {
            &#runtime::__private::Schema::Payload(#schema)
        }
    } else if let Some(position) = position {
        quote! {
            &#runtime::__private::Schema::Order(#position, #schema)
        }
    } else {
        schema
    }
}

fn variant_logical_schema(
    fields: &Fields,
    ordering: Option<&ResolvedGroup>,
    item_name: &Ident,
    runtime: &TokenStream2,
) -> TokenStream2 {
    match fields {
        Fields::Unit => quote! {
            &#runtime::__private::Schema::Leaf("unit")
        },
        _ => struct_logical_schema(fields, ordering, item_name, runtime),
    }
}

// ------------------------------------------------------------------------- //
// Storable implementations
// ------------------------------------------------------------------------- //

fn expand_storable_impl(input: &DeriveInput, runtime: &TokenStream2) -> TokenStream2 {
    let name = &input.ident;
    let rkyv = rkyv_path(runtime);

    quote! {
        #[allow(non_local_definitions)]
        impl #runtime::logical::Storable for #name
        where
            #name: #runtime::__private::ArchivedOrd,
        {
            const SCHEMA: &'static #runtime::__private::Schema =
                <#name as #runtime::logical::RkyvAdmitted>::SCHEMA;

            type Input = #name;
            type Owned = #name;
            type View<'a> = &'a <#name as #rkyv::Archive>::Archived;
            type Bytes<'a> = #rkyv::util::AlignedVec;

            fn cmp_view(
                left: &Self::View<'_>,
                right: &Self::View<'_>,
            ) -> ::core::cmp::Ordering {
                <Self as #runtime::__private::ArchivedOrd>::cmp_archived_field(*left, *right)
            }

            fn bytes(
                value: &Self::Input,
            ) -> ::core::result::Result<Self::Bytes<'_>, #runtime::logical::CodecErr> {
                const { #runtime::logical::assert_admitted::<#name>() };

                #rkyv::to_bytes::<#rkyv::rancor::Error>(value).map_err(|error| {
                    #runtime::logical::CodecErr::new(
                        #runtime::logical::CodecPhase::Bytes,
                        ::std::string::ToString::to_string(&error),
                    )
                })
            }

            fn view(
                bytes: &[u8],
            ) -> ::core::result::Result<Self::View<'_>, #runtime::logical::CodecErr> {
                const { #runtime::logical::assert_admitted::<#name>() };

                #rkyv::access::<<#name as #rkyv::Archive>::Archived, #rkyv::rancor::Error>(bytes)
                    .map_err(|error| {
                        #runtime::logical::CodecErr::new(
                            #runtime::logical::CodecPhase::View,
                            ::std::string::ToString::to_string(&error),
                        )
                    })
            }

            fn to_owned(
                view: Self::View<'_>,
            ) -> ::core::result::Result<Self::Owned, #runtime::logical::CodecErr> {
                #rkyv::deserialize::<#name, #rkyv::rancor::Error>(view).map_err(|error| {
                    #runtime::logical::CodecErr::new(
                        #runtime::logical::CodecPhase::ToOwned,
                        ::std::string::ToString::to_string(&error),
                    )
                })
            }
        }
    }
}

fn expand_newtype_storable_impl(
    input: &DeriveInput,
    runtime: &TokenStream2,
) -> Result<TokenStream2, Error> {
    let name = &input.ident;
    let storage_name = name.unraw().to_string();
    let (inner, member, construct) = collect_newtype_field(input)?;
    let inner = rewrite_self_type(&inner, name);

    Ok(quote! {
        #[allow(non_local_definitions)]
        impl #runtime::logical::Storable for #name
        where
            #inner: #runtime::logical::Storable<Input = #inner, Owned = #inner>,
        {
            const SCHEMA: &'static #runtime::__private::Schema =
                &#runtime::__private::Schema::Newtype(
                    ::core::concat!(::core::module_path!(), "::", #storage_name),
                    <#inner as #runtime::logical::Storable>::SCHEMA,
                );

            type Input = #name;
            type Owned = #name;
            type View<'a> = <#inner as #runtime::logical::Storable>::View<'a>;
            type Bytes<'a> = <#inner as #runtime::logical::Storable>::Bytes<'a>;

            fn fixed_width() -> ::core::option::Option<usize> {
                <#inner as #runtime::logical::Storable>::fixed_width()
            }

            fn cmp_view(
                left: &Self::View<'_>,
                right: &Self::View<'_>,
            ) -> ::core::cmp::Ordering {
                <#inner as #runtime::logical::Storable>::cmp_view(left, right)
            }

            fn bytes(
                value: &Self::Input,
            ) -> ::core::result::Result<Self::Bytes<'_>, #runtime::logical::CodecErr> {
                <#inner as #runtime::logical::Storable>::bytes(&value.#member)
            }

            fn view(
                bytes: &[u8],
            ) -> ::core::result::Result<Self::View<'_>, #runtime::logical::CodecErr> {
                <#inner as #runtime::logical::Storable>::view(bytes)
            }

            fn to_owned(
                view: Self::View<'_>,
            ) -> ::core::result::Result<Self::Owned, #runtime::logical::CodecErr> {
                let field = <#inner as #runtime::logical::Storable>::to_owned(view)?;
                ::core::result::Result::Ok(#construct)
            }
        }

        const _: () = <#name as #runtime::logical::Storable>::SCHEMA.validate();
    })
}

fn collect_newtype_field(input: &DeriveInput) -> Result<(Type, syn::Member, TokenStream2), Error> {
    let data = match &input.data {
        Data::Struct(data) => data,
        Data::Enum(_) => {
            return Err(Error::new_spanned(
                &input.ident,
                "`newtype` mode requires a single-field struct; enums are not supported",
            ));
        }
        Data::Union(_) => {
            return Err(Error::new_spanned(
                &input.ident,
                "holotype newtype mode does not support unions",
            ));
        }
    };

    let mut fields = data.fields.iter().enumerate();
    let (index, field) = fields.next().ok_or_else(|| {
        Error::new_spanned(
            &input.ident,
            "`newtype` mode requires exactly one field; this type has none",
        )
    })?;

    if fields.next().is_some() {
        return Err(Error::new_spanned(
            &input.ident,
            "`newtype` mode requires exactly one field; this type has more than one",
        ));
    }

    let member = match &field.ident {
        Some(name) => syn::Member::Named(name.clone()),
        None => syn::Member::Unnamed(syn::Index {
            index: index as u32,
            span: field.span(),
        }),
    };

    let construct = match &field.ident {
        Some(name) => quote!(Self { #name: field }),
        None => quote!(Self(field)),
    };

    Ok((field.ty.clone(), member, construct))
}

// ------------------------------------------------------------------------- //
// Archived comparison implementations
// ------------------------------------------------------------------------- //

fn expand_archived_ord_impl(
    input: &DeriveInput,
    ordering: &ResolvedOrdering,
    runtime: &TokenStream2,
) -> Result<TokenStream2, Error> {
    match (&input.data, ordering) {
        (Data::Struct(data), ResolvedOrdering::Struct(ordering)) => {
            expand_struct_archived_ord(input, data, ordering, runtime)
        }
        (Data::Enum(data), ResolvedOrdering::Enum { variants, fields }) => {
            expand_enum_archived_ord(input, data, variants, fields, runtime)
        }
        (Data::Union(_), ResolvedOrdering::Union) => Err(Error::new_spanned(
            &input.ident,
            "ordering cannot be derived for unions",
        )),
        _ => unreachable!("resolved ordering shape matches the source item"),
    }
}

fn source_identifiers(item_name: &Ident, types: &[Type]) -> HashSet<String> {
    let mut identifiers = HashSet::new();
    identifiers.insert(item_name.unraw().to_string());

    for ty in types {
        insert_token_identifiers(ty.to_token_stream(), &mut identifiers);
    }

    identifiers
}

fn insert_token_identifiers(tokens: TokenStream2, identifiers: &mut HashSet<String>) {
    for token in tokens {
        match token {
            proc_macro2::TokenTree::Group(group) => {
                insert_token_identifiers(group.stream(), identifiers);
            }
            proc_macro2::TokenTree::Ident(identifier) => {
                identifiers.insert(identifier.unraw().to_string());
            }
            proc_macro2::TokenTree::Literal(_) | proc_macro2::TokenTree::Punct(_) => {}
        }
    }
}

fn collision_free_alias(
    base: &str,
    span: proc_macro2::Span,
    occupied: &mut HashSet<String>,
) -> Ident {
    let mut candidate = base.to_owned();
    while occupied.contains(&candidate) {
        candidate.push('_');
    }
    occupied.insert(candidate.clone());

    Ident::new(&candidate, span)
}

fn expand_struct_archived_ord(
    input: &DeriveInput,
    data: &DataStruct,
    ordering: &ResolvedGroup,
    runtime: &TokenStream2,
) -> Result<TokenStream2, Error> {
    let name = &input.ident;
    let fields = &data.fields;
    let types = fields
        .iter()
        .map(|field| rewrite_self_type(&field.ty, name))
        .collect::<Vec<_>>();
    debug_assert_eq!(types.len(), ordering.children.len());

    let mut occupied_aliases = source_identifiers(name, &types);
    let aliases = types
        .iter()
        .enumerate()
        .map(|(index, ty)| {
            collision_free_alias(&format!("__Field{index}"), ty.span(), &mut occupied_aliases)
        })
        .collect::<Vec<_>>();
    let alias_items = types
        .iter()
        .zip(aliases.iter())
        .enumerate()
        .filter(|(index, _)| !ordering.is_payload(*index))
        .map(|(_, (ty, alias))| {
            quote_spanned! {ty.span()=>
                #[allow(dead_code, non_camel_case_types)]
                type #alias = #ty;
            }
        })
        .collect::<Vec<_>>();
    let compared_aliases = aliases
        .iter()
        .enumerate()
        .filter(|(index, _)| !ordering.is_payload(*index))
        .map(|(_, alias)| alias.clone())
        .collect::<Vec<_>>();
    // These eager bounds make an unsupported field fail at its declaration.
    let cmp_bounds = archived_ord_where(&compared_aliases, runtime);
    let archived_cmp_body = archived_member_chain(
        fields,
        ordering,
        &aliases,
        quote!(left),
        quote!(right),
        runtime,
    );

    Ok(quote! {
        #[doc(hidden)]
        #[allow(
            dead_code,
            non_camel_case_types,
            non_local_definitions,
            non_snake_case,
            private_bounds,
            private_interfaces,
            unreachable_patterns
        )]
        const _: () = {
            #( #alias_items )*

            impl #runtime::__private::ArchivedOrd for #name
            #cmp_bounds
            {
                fn cmp_archived_field(
                    left: &#runtime::__private::rkyv::Archived<Self>,
                    right: &#runtime::__private::rkyv::Archived<Self>,
                ) -> ::core::cmp::Ordering {
                    #archived_cmp_body
                }
            }
        };
    })
}

fn expand_enum_archived_ord(
    input: &DeriveInput,
    data: &DataEnum,
    variant_ordering: &ResolvedGroup,
    field_ordering: &[ResolvedGroup],
    runtime: &TokenStream2,
) -> Result<TokenStream2, Error> {
    debug_assert_eq!(data.variants.len(), variant_ordering.children.len());
    debug_assert_eq!(data.variants.len(), field_ordering.len());

    let name = &input.ident;
    let rkyv = rkyv_path(runtime);
    let variant_types = data
        .variants
        .iter()
        .map(|variant| {
            variant
                .fields
                .iter()
                .map(|field| rewrite_self_type(&field.ty, name))
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    let all_types = variant_types.iter().flatten().cloned().collect::<Vec<_>>();
    let mut occupied_aliases = source_identifiers(name, &all_types);
    let archived_alias = collision_free_alias("Archived", name.span(), &mut occupied_aliases);
    let mut variant_aliases = Vec::with_capacity(variant_types.len());
    for (variant_index, types) in variant_types.iter().enumerate() {
        let mut aliases = Vec::with_capacity(types.len());
        for (field_index, ty) in types.iter().enumerate() {
            aliases.push(collision_free_alias(
                &format!("__Variant{variant_index}Field{field_index}"),
                ty.span(),
                &mut occupied_aliases,
            ));
        }
        variant_aliases.push(aliases);
    }

    let mut alias_items = Vec::new();
    let mut compared_aliases = Vec::new();
    for ((types, aliases), ordering) in variant_types
        .iter()
        .zip(variant_aliases.iter())
        .zip(field_ordering.iter())
    {
        debug_assert_eq!(types.len(), ordering.children.len());

        for (index, (ty, alias)) in types.iter().zip(aliases.iter()).enumerate() {
            if ordering.is_payload(index) {
                continue;
            }

            alias_items.push(quote_spanned! {ty.span()=>
                #[allow(dead_code, non_camel_case_types)]
                type #alias = #ty;
            });
            compared_aliases.push(alias.clone());
        }
    }

    // These eager bounds make an unsupported field fail at its declaration.
    let cmp_bounds = archived_ord_where(&compared_aliases, runtime);
    let mut rank_by_declaration = vec![usize::MAX; data.variants.len()];
    for (rank, declaration_index) in variant_ordering
        .comparison_order
        .iter()
        .copied()
        .enumerate()
    {
        rank_by_declaration[declaration_index] = rank;
    }
    debug_assert!(rank_by_declaration.iter().all(|rank| *rank != usize::MAX));
    let rank_arms = data
        .variants
        .iter()
        .zip(rank_by_declaration)
        .map(|(variant, rank)| {
            let variant_name = &variant.ident;
            match &variant.fields {
                Fields::Unit => quote! { #archived_alias::#variant_name => #rank, },
                Fields::Unnamed(_) => quote! { #archived_alias::#variant_name(..) => #rank, },
                Fields::Named(_) => quote! { #archived_alias::#variant_name { .. } => #rank, },
            }
        })
        .collect::<Vec<_>>();
    let left_rank_arms = rank_arms.clone();
    let right_rank_arms = rank_arms;
    let same_variant_arms = data
        .variants
        .iter()
        .zip(field_ordering.iter())
        .zip(variant_aliases.iter())
        .map(|((variant, ordering), aliases)| {
            archived_variant_arm(variant, ordering, aliases, &archived_alias, runtime)
        })
        .collect::<Vec<_>>();
    let archived_cmp_body = if data.variants.is_empty() {
        quote! {
            let _ = (left, right);
            ::core::cmp::Ordering::Equal
        }
    } else {
        quote! {
            type #archived_alias = #rkyv::Archived<#name>;

            let left_rank = match left {
                #( #left_rank_arms )*
            };
            let right_rank = match right {
                #( #right_rank_arms )*
            };

            match left_rank.cmp(&right_rank) {
                ::core::cmp::Ordering::Equal => {}
                ordering => return ordering,
            }

            match (left, right) {
                #( #same_variant_arms, )*
                _ => unreachable!("equal variant ranks must identify the same variant"),
            }
        }
    };

    Ok(quote! {
        #[doc(hidden)]
        #[allow(
            dead_code,
            non_camel_case_types,
            non_local_definitions,
            non_snake_case,
            private_bounds,
            private_interfaces,
            unreachable_patterns
        )]
        const _: () = {
            #( #alias_items )*

            impl #runtime::__private::ArchivedOrd for #name
            #cmp_bounds
            {
                fn cmp_archived_field(
                    left: &#runtime::__private::rkyv::Archived<Self>,
                    right: &#runtime::__private::rkyv::Archived<Self>,
                ) -> ::core::cmp::Ordering {
                    #archived_cmp_body
                }
            }
        };
    })
}

fn archived_member_chain(
    fields: &Fields,
    ordering: &ResolvedGroup,
    aliases: &[Ident],
    left: TokenStream2,
    right: TokenStream2,
    runtime: &TokenStream2,
) -> TokenStream2 {
    debug_assert_eq!(fields.len(), ordering.children.len());
    debug_assert_eq!(fields.len(), aliases.len());

    let comparisons = ordering
        .comparison_order
        .iter()
        .copied()
        .map(|declaration_index| {
            let member = member(fields, declaration_index);
            let alias = &aliases[declaration_index];
            quote! {
                match <#alias as #runtime::__private::ArchivedOrd>::cmp_archived_field(
                    &#left.#member,
                    &#right.#member,
                ) {
                    ::core::cmp::Ordering::Equal => {}
                    ordering => return ordering,
                }
            }
        });

    quote! {
        #( #comparisons )*
        ::core::cmp::Ordering::Equal
    }
}

fn archived_binding_chain(
    ordering: &ResolvedGroup,
    aliases: &[Ident],
    left: &[Ident],
    right: &[Ident],
    runtime: &TokenStream2,
) -> TokenStream2 {
    debug_assert_eq!(ordering.children.len(), aliases.len());
    debug_assert_eq!(ordering.children.len(), left.len());
    debug_assert_eq!(ordering.children.len(), right.len());

    let comparisons = ordering
        .comparison_order
        .iter()
        .copied()
        .map(|declaration_index| {
            let alias = &aliases[declaration_index];
            let left = &left[declaration_index];
            let right = &right[declaration_index];
            quote! {
                match <#alias as #runtime::__private::ArchivedOrd>::cmp_archived_field(
                    #left,
                    #right,
                ) {
                    ::core::cmp::Ordering::Equal => {}
                    ordering => return ordering,
                }
            }
        });

    quote! {
        #( #comparisons )*
        ::core::cmp::Ordering::Equal
    }
}

fn archived_variant_arm(
    variant: &syn::Variant,
    ordering: &ResolvedGroup,
    aliases: &[Ident],
    archived_alias: &Ident,
    runtime: &TokenStream2,
) -> TokenStream2 {
    let variant_name = &variant.ident;
    debug_assert_eq!(variant.fields.len(), ordering.children.len());
    debug_assert_eq!(variant.fields.len(), aliases.len());

    match &variant.fields {
        Fields::Unit => quote! {
            (#archived_alias::#variant_name, #archived_alias::#variant_name) => {
                ::core::cmp::Ordering::Equal
            }
        },
        Fields::Unnamed(fields) => {
            let left = (0..fields.unnamed.len())
                .map(|index| format_ident!("__holotype_left_{index}"))
                .collect::<Vec<_>>();
            let right = (0..fields.unnamed.len())
                .map(|index| format_ident!("__holotype_right_{index}"))
                .collect::<Vec<_>>();
            let left_pattern = left.iter().enumerate().map(|(index, binding)| {
                if ordering.is_payload(index) {
                    quote! { _ }
                } else {
                    quote! { #binding }
                }
            });
            let right_pattern = right.iter().enumerate().map(|(index, binding)| {
                if ordering.is_payload(index) {
                    quote! { _ }
                } else {
                    quote! { #binding }
                }
            });
            let comparison = archived_binding_chain(ordering, aliases, &left, &right, runtime);

            quote! {
                (
                    #archived_alias::#variant_name( #( #left_pattern ),* ),
                    #archived_alias::#variant_name( #( #right_pattern ),* ),
                ) => {
                    #comparison
                }
            }
        }
        Fields::Named(fields) => {
            let left = (0..fields.named.len())
                .map(|index| format_ident!("__holotype_left_{index}"))
                .collect::<Vec<_>>();
            let right = (0..fields.named.len())
                .map(|index| format_ident!("__holotype_right_{index}"))
                .collect::<Vec<_>>();
            let left_pattern = fields
                .named
                .iter()
                .enumerate()
                .filter_map(|(index, field)| {
                    if ordering.is_payload(index) {
                        return None;
                    }

                    let field_name = field.ident.as_ref().expect("named field has an ident");
                    let binding = &left[index];
                    Some(quote! { #field_name: #binding })
                });
            let right_pattern = fields
                .named
                .iter()
                .enumerate()
                .filter_map(|(index, field)| {
                    if ordering.is_payload(index) {
                        return None;
                    }

                    let field_name = field.ident.as_ref().expect("named field has an ident");
                    let binding = &right[index];
                    Some(quote! { #field_name: #binding })
                });
            let omitted_fields = ordering
                .children
                .iter()
                .any(|child| child.payload.is_some());
            let left_rest = omitted_fields.then(|| quote! { .. });
            let right_rest = omitted_fields.then(|| quote! { .. });
            let comparison = archived_binding_chain(ordering, aliases, &left, &right, runtime);

            quote! {
                (
                    #archived_alias::#variant_name { #( #left_pattern, )* #left_rest },
                    #archived_alias::#variant_name { #( #right_pattern, )* #right_rest },
                ) => {
                    #comparison
                }
            }
        }
    }
}

fn member(fields: &Fields, declaration_index: usize) -> syn::Member {
    let field = fields
        .iter()
        .nth(declaration_index)
        .expect("declaration index is in range");
    match &field.ident {
        Some(name) => syn::Member::Named(name.clone()),
        None => syn::Member::Unnamed(syn::Index {
            index: declaration_index as u32,
            span: field.span(),
        }),
    }
}

fn archived_ord_where(aliases: &[Ident], runtime: &TokenStream2) -> TokenStream2 {
    if aliases.is_empty() {
        return TokenStream2::new();
    }

    let predicates = aliases.iter().map(|alias| {
        quote_spanned! {alias.span()=>
            #alias: #runtime::__private::ArchivedOrd
        }
    });

    quote! {
        where
            #( #predicates, )*
    }
}

// ------------------------------------------------------------------------- //
// Member collection and validation
// ------------------------------------------------------------------------- //

struct ConcreteSelf<'a> {
    item_name: &'a Ident,
}

impl ConcreteSelf<'_> {
    fn rewrite_leading_self(&self, path: &mut syn::Path) {
        if path.leading_colon.is_none()
            && let Some(first) = path.segments.first_mut()
            && first.ident == "Self"
        {
            let span = first.ident.span();
            first.ident = self.item_name.clone();
            first.ident.set_span(span);
        }
    }
}

impl Fold for ConcreteSelf<'_> {
    fn fold_type_path(&mut self, mut path: syn::TypePath) -> syn::TypePath {
        path = syn::fold::fold_type_path(self, path);

        if path.qself.is_none() {
            self.rewrite_leading_self(&mut path.path);
        }

        path
    }

    fn fold_expr_path(&mut self, mut path: syn::ExprPath) -> syn::ExprPath {
        path = syn::fold::fold_expr_path(self, path);

        if path.qself.is_none() {
            self.rewrite_leading_self(&mut path.path);
        }

        path
    }
}

fn rewrite_self_type(ty: &Type, item_name: &Ident) -> Type {
    ConcreteSelf { item_name }.fold_type(ty.clone())
}

fn collect_member_types(input: &DeriveInput) -> Result<Vec<Type>, Error> {
    let mut types = Vec::new();

    let mut push_fields = |fields: &Fields| {
        for field in fields {
            types.push(rewrite_self_type(&field.ty, &input.ident));
        }
    };

    match &input.data {
        Data::Struct(data) => push_fields(&data.fields),
        Data::Enum(data) => {
            for variant in &data.variants {
                push_fields(&variant.fields);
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

fn validate_admitted_shape(input: &DeriveInput) -> Result<(), Error> {
    validate_common_shape(input)?;
    reject_rkyv_type_generics(input)?;
    reject_rkyv_const_generics(input)?;
    reject_enum_tag_layout(input)?;
    reject_admitted_representation(input)?;
    Ok(())
}

fn validate_newtype_shape(input: &DeriveInput) -> Result<(), Error> {
    reject_unions(input)?;
    reject_lifetimes(input)?;
    reject_conditional_compilation(input)?;
    reject_packed_representation(input)?;
    reject_newtype_type_generics(input)?;
    reject_newtype_const_generics(input)?;
    collect_newtype_field(input)?;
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
            "holotype does not support unions",
        ));
    }

    Ok(())
}

fn reject_lifetimes(input: &DeriveInput) -> Result<(), Error> {
    if let Some(lifetime) = input.generics.lifetimes().next() {
        return Err(Error::new_spanned(
            lifetime,
            "holotype payloads with lifetime parameters are not supported",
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

fn reject_newtype_type_generics(input: &DeriveInput) -> Result<(), Error> {
    if let Some(param) = input.generics.type_params().next() {
        return Err(Error::new_spanned(
            param,
            "holotype newtype mode does not support generic type parameters",
        ));
    }

    Ok(())
}

fn reject_newtype_const_generics(input: &DeriveInput) -> Result<(), Error> {
    if let Some(param) = input.generics.const_params().next() {
        return Err(Error::new_spanned(
            param,
            "holotype newtype mode does not support const generic parameters",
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
                    meta.error("#[repr(align(...))] is not supported on holotype rkyv payloads")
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

fn reject_packed_representation(input: &DeriveInput) -> Result<(), Error> {
    for attr in &input.attrs {
        if !path_is_unraw_ident(attr.path(), "repr") {
            continue;
        }

        attr.parse_nested_meta(|meta| {
            if path_is_unraw_ident(&meta.path, "packed") {
                return Err(meta.error(
                    "#[repr(packed)] is not supported because newtype delegation requires an \
                     aligned field reference",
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
                "custom `#[rkyv(...)]` attributes are not supported on holotype payloads",
            ));
        }
    }
    Ok(())
}

fn union_span(data: &Data) -> proc_macro2::Span {
    match data {
        Data::Union(data) => data.union_token.span,
        _ => proc_macro2::Span::call_site(),
    }
}

// ------------------------------------------------------------------------- //
// Emitted crate paths
// ------------------------------------------------------------------------- //

fn resolve_runtime_path() -> Result<TokenStream2, Error> {
    match crate_name("holotype") {
        Ok(FoundCrate::Itself) => Ok(quote!(::holotype)),
        Ok(FoundCrate::Name(name)) => {
            let name = name.replace('-', "_");
            let path = syn::parse_str::<syn::Path>(&format!("::{name}"))
                .or_else(|_| syn::parse_str::<syn::Path>(&format!("::r#{name}")))
                .map_err(|_| {
                    Error::new(
                        proc_macro2::Span::call_site(),
                        format!(
                            "the resolved holotype dependency key `{name}` cannot be used as a \
                             Rust crate path"
                        ),
                    )
                })?;
            Ok(quote!(#path))
        }
        Err(_) => Err(Error::new(
            proc_macro2::Span::call_site(),
            "could not resolve the `holotype` runtime crate; add `holotype` as a direct \
             dependency (the Cargo dependency key may be renamed)",
        )),
    }
}

fn rkyv_path(runtime: &TokenStream2) -> TokenStream2 {
    quote!(#runtime::__private::rkyv)
}
