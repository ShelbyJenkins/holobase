//! redbdber-derive - storage and structural ordering macros
//! =========================================================
//!
//! `#[redbdber]` derives rkyv storage, admission, `Storable`, and archived-field
//! comparison for a logical root. Fields and enum variants compare ascending in
//! resolved local order, defaulting to declaration order. A
//! `#[redbdber(<position>)]` helper selects one position in an exhaustive local
//! permutation.
//!
//! `#[redbdber(payload)]` keeps a field in storage and admission while omitting
//! it from comparison. The logical schema retains the field and marks its
//! occurrence as payload. A payload field does not need to participate in
//! recursive ordering. The macro consumes both helper forms before emitting
//! rkyv derives.
//!
//! `#[redbdber(newtype)]` defines a nominal transparent storage wrapper around
//! one existing owned `Storable` root. Its schema includes the wrapper name,
//! while encoding and root comparison delegate to the inner root.

use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote, quote_spanned};
use syn::{
    Data, DataEnum, DataStruct, DeriveInput, Error, Fields, Ident, Token, Type, parse::Parser,
    parse_macro_input, punctuated::Punctuated, spanned::Spanned,
};

#[proc_macro_attribute]
pub fn redbdber(args: TokenStream, item: TokenStream) -> TokenStream {
    let newtype = match parse_newtype_mode(args.into()) {
        Ok(newtype) => newtype,
        Err(error) => return error.into_compile_error().into(),
    };

    let mut input = parse_macro_input!(item as DeriveInput);
    let expansion = if newtype {
        if let Err(error) = reject_helpers(
            &input,
            "`#[redbdber(newtype)]` delegates schema and ordering and does not accept helpers",
        ) {
            return error.into_compile_error().into();
        }

        expand_newtype(&input)
    } else {
        let ordering = match ResolvedOrdering::take(&mut input) {
            Ok(ordering) => ordering,
            Err(error) => return error.into_compile_error().into(),
        };

        expand_structural(&input, &ordering)
    };

    expansion.unwrap_or_else(Error::into_compile_error).into()
}

#[proc_macro_derive(RkyvAdmitted, attributes(rkyv, redbdber))]
pub fn derive_rkyv_admitted(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    if let Err(error) = reject_helpers(
        &input,
        "`#[redbdber(...)]` helpers are interpreted only by `#[redbdber]`",
    ) {
        return error.into_compile_error().into();
    }

    expand_rkyv_admitted(&input)
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

fn parse_newtype_mode(args: TokenStream2) -> Result<bool, Error> {
    let parser = Punctuated::<Ident, Token![,]>::parse_terminated;
    let arguments = parser.parse2(args)?;
    let mut newtype = false;

    for argument in arguments {
        let mode = argument.to_string();
        match mode.as_str() {
            "newtype" => {
                if newtype {
                    return Err(Error::new_spanned(argument, "duplicate `newtype` mode"));
                }
                newtype = true;
            }
            _ => {
                return Err(Error::new_spanned(
                    argument,
                    "`#[redbdber]` accepts no argument or `newtype`",
                ));
            }
        }
    }

    Ok(newtype)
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
        Some(syn::Expr::Path(path)) if path.qself.is_none() && path.path.is_ident("payload") => {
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
            if !attribute.path().is_ident("redbdber") {
                retained.push(attribute);
                continue;
            }

            let syntax_message = match kind {
                ChildKind::Field => {
                    "field helper must be `#[redbdber(payload)]` or `#[redbdber(<position>)]`"
                }
                ChildKind::Variant => "enum variant helper must be `#[redbdber(<position>)]`",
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
                        if path.qself.is_none() && path.path.is_ident("payload") =>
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
                .all(|attribute| !attribute.path().is_ident("redbdber")),
            "resolved children must not retain #[redbdber(...)] helpers"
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
            .find(|attribute| attribute.path().is_ident("redbdber"))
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
            .find(|attribute| attribute.path().is_ident("redbdber"))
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
) -> Result<TokenStream2, Error> {
    validate_admitted_shape(input)?;

    let item = input;
    let derive_rkyv = derive_rkyv_path();
    let admission = expand_admission_items(input, Some(ordering))?;
    let archived_ord = expand_archived_ord_impl(input, ordering)?;
    let storable = expand_storable_impl(input);

    Ok(quote! {
        #[derive(#derive_rkyv::Archive, #derive_rkyv::Serialize, #derive_rkyv::Deserialize)]
        #[rkyv(crate = #derive_rkyv)]
        #item

        #admission

        #archived_ord

        #storable
    })
}

fn expand_newtype(input: &DeriveInput) -> Result<TokenStream2, Error> {
    validate_newtype_shape(input)?;

    let item = input;
    let storable = expand_newtype_storable_impl(input)?;

    Ok(quote! {
        #item

        #storable
    })
}

fn expand_rkyv_admitted(input: &DeriveInput) -> Result<TokenStream2, Error> {
    validate_admitted_shape(input)?;
    expand_admission_items(input, None)
}

// ------------------------------------------------------------------------- //
// Admission items: SCHEMA + STRUCTURE_CHECK + eager witnesses
// ------------------------------------------------------------------------- //

fn expand_admission_items(
    input: &DeriveInput,
    ordering: Option<&ResolvedOrdering>,
) -> Result<TokenStream2, Error> {
    let name = &input.ident;
    let schema = logical_schema_tokens(&input.data, ordering)?;
    let member_types = collect_member_types(input)?;
    let structure_check = structure_check_tokens(&member_types);
    let rkyv = rkyv_path();

    let size_sum = if matches!(input.data, Data::Struct(_)) {
        let sizes = member_types.iter().map(|ty| {
            quote_spanned! {ty.span()=>
                ::core::mem::size_of::<<#ty as #rkyv::Archive>::Archived>()
            }
        });
        quote! {
            const _: () = ::redbdber::logical::assert_archived_size_sum::<#name>(
                0 #( + #sizes )*
            );
        }
    } else {
        TokenStream2::new()
    };

    Ok(quote! {
        unsafe impl ::redbdber::logical::RkyvAdmitted for #name {
            const SCHEMA: &'static ::redbdber::__private::Schema = #schema;

            const STRUCTURE_CHECK: () = #structure_check;
        }

        const _: () = ::redbdber::logical::assert_admitted::<#name>();

        #size_sum
    })
}

fn structure_check_tokens(member_types: &[Type]) -> TokenStream2 {
    let checks = member_types.iter().map(|ty| {
        quote_spanned! {ty.span()=>
            ::redbdber::logical::assert_admitted::<#ty>();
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
    data: &Data,
    ordering: Option<&ResolvedOrdering>,
) -> Result<TokenStream2, Error> {
    match data {
        Data::Struct(data) => {
            let ordering = match ordering {
                Some(ResolvedOrdering::Struct(ordering)) => Some(ordering),
                None => None,
                _ => unreachable!("resolved ordering shape matches the source item"),
            };
            Ok(struct_logical_schema(&data.fields, ordering))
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
                let name = variant.ident.to_string();
                let fields = field_ordering.and_then(|fields| fields.get(index));
                let schema = variant_logical_schema(&variant.fields, fields);
                let schema = if let Some(position) =
                    variant_ordering.and_then(|ordering| ordering.position(index))
                {
                    quote! {
                        &::redbdber::__private::Schema::Order(#position, #schema)
                    }
                } else {
                    schema
                };
                quote! {
                    ::redbdber::__private::SchemaEntry { name: #name, schema: #schema }
                }
            });

            Ok(quote! {
                &::redbdber::__private::Schema::Variants(&[ #( #variants ),* ])
            })
        }
        Data::Union(_) => Err(Error::new(
            union_span(data),
            "redbdber does not support unions",
        )),
    }
}

fn struct_logical_schema(fields: &Fields, ordering: Option<&ResolvedGroup>) -> TokenStream2 {
    debug_assert!(ordering.is_none_or(|ordering| ordering.children.len() == fields.len()));

    match fields {
        Fields::Named(named) => {
            let entries = named.named.iter().enumerate().map(|(index, field)| {
                let name = field
                    .ident
                    .as_ref()
                    .expect("named field has an ident")
                    .to_string();
                let payload = ordering.is_some_and(|ordering| ordering.is_payload(index));
                let position = ordering.and_then(|ordering| ordering.position(index));
                let schema = field_logical_schema(field, payload, position);
                quote! {
                    ::redbdber::__private::SchemaEntry {
                        name: #name,
                        schema: #schema,
                    }
                }
            });
            quote! {
                &::redbdber::__private::Schema::Fields(&[ #( #entries ),* ])
            }
        }
        Fields::Unnamed(unnamed) => {
            let entries = unnamed.unnamed.iter().enumerate().map(|(index, field)| {
                let payload = ordering.is_some_and(|ordering| ordering.is_payload(index));
                let position = ordering.and_then(|ordering| ordering.position(index));
                field_logical_schema(field, payload, position)
            });
            quote! {
                &::redbdber::__private::Schema::Tuple(&[ #( #entries ),* ])
            }
        }
        Fields::Unit => quote! {
            &::redbdber::__private::Schema::Fields(&[])
        },
    }
}

fn field_logical_schema(field: &syn::Field, payload: bool, position: Option<u64>) -> TokenStream2 {
    debug_assert!(!payload || position.is_none());
    let ty = &field.ty;
    let schema = quote! {
        <#ty as ::redbdber::logical::RkyvAdmitted>::SCHEMA
    };

    if payload {
        quote! {
            &::redbdber::__private::Schema::Payload(#schema)
        }
    } else if let Some(position) = position {
        quote! {
            &::redbdber::__private::Schema::Order(#position, #schema)
        }
    } else {
        schema
    }
}

fn variant_logical_schema(fields: &Fields, ordering: Option<&ResolvedGroup>) -> TokenStream2 {
    match fields {
        Fields::Unit => quote! {
            &::redbdber::__private::Schema::Leaf("unit")
        },
        _ => struct_logical_schema(fields, ordering),
    }
}

// ------------------------------------------------------------------------- //
// Storable implementations
// ------------------------------------------------------------------------- //

fn expand_storable_impl(input: &DeriveInput) -> TokenStream2 {
    let name = &input.ident;
    let rkyv = rkyv_path();

    quote! {
        impl ::redbdber::logical::Storable for #name
        where
            #name: ::redbdber::__private::ArchivedOrd,
        {
            const SCHEMA: &'static ::redbdber::__private::Schema =
                <#name as ::redbdber::logical::RkyvAdmitted>::SCHEMA;

            type Input = #name;
            type Owned = #name;
            type View<'a> = &'a <#name as #rkyv::Archive>::Archived;
            type Bytes<'a> = #rkyv::util::AlignedVec;

            fn cmp_view(
                left: &Self::View<'_>,
                right: &Self::View<'_>,
            ) -> ::core::cmp::Ordering {
                <Self as ::redbdber::__private::ArchivedOrd>::cmp_archived_field(*left, *right)
            }

            fn bytes(
                value: &Self::Input,
            ) -> ::core::result::Result<Self::Bytes<'_>, ::redbdber::logical::CodecErr> {
                const { ::redbdber::logical::assert_admitted::<#name>() };

                #rkyv::to_bytes::<#rkyv::rancor::Error>(value).map_err(|error| {
                    ::redbdber::logical::CodecErr::new(
                        ::redbdber::logical::CodecPhase::Bytes,
                        ::std::string::ToString::to_string(&error),
                    )
                })
            }

            fn view(
                bytes: &[u8],
            ) -> ::core::result::Result<Self::View<'_>, ::redbdber::logical::CodecErr> {
                const { ::redbdber::logical::assert_admitted::<#name>() };

                #rkyv::access::<<#name as #rkyv::Archive>::Archived, #rkyv::rancor::Error>(bytes)
                    .map_err(|error| {
                        ::redbdber::logical::CodecErr::new(
                            ::redbdber::logical::CodecPhase::View,
                            ::std::string::ToString::to_string(&error),
                        )
                    })
            }

            fn to_owned(
                view: Self::View<'_>,
            ) -> ::core::result::Result<Self::Owned, ::redbdber::logical::CodecErr> {
                #rkyv::deserialize::<#name, #rkyv::rancor::Error>(view).map_err(|error| {
                    ::redbdber::logical::CodecErr::new(
                        ::redbdber::logical::CodecPhase::ToOwned,
                        ::std::string::ToString::to_string(&error),
                    )
                })
            }
        }
    }
}

fn expand_newtype_storable_impl(input: &DeriveInput) -> Result<TokenStream2, Error> {
    let name = &input.ident;
    let storage_name = name.to_string();
    let (inner, member, construct) = collect_newtype_field(input)?;

    Ok(quote! {
        impl ::redbdber::logical::Storable for #name
        where
            #inner: ::redbdber::logical::Storable<Input = #inner, Owned = #inner>,
        {
            const SCHEMA: &'static ::redbdber::__private::Schema =
                &::redbdber::__private::Schema::Newtype(
                    #storage_name,
                    <#inner as ::redbdber::logical::Storable>::SCHEMA,
                );

            type Input = #name;
            type Owned = #name;
            type View<'a> = <#inner as ::redbdber::logical::Storable>::View<'a>;
            type Bytes<'a> = <#inner as ::redbdber::logical::Storable>::Bytes<'a>;

            fn fixed_width() -> ::core::option::Option<usize> {
                <#inner as ::redbdber::logical::Storable>::fixed_width()
            }

            fn cmp_view(
                left: &Self::View<'_>,
                right: &Self::View<'_>,
            ) -> ::core::cmp::Ordering {
                <#inner as ::redbdber::logical::Storable>::cmp_view(left, right)
            }

            fn bytes(
                value: &Self::Input,
            ) -> ::core::result::Result<Self::Bytes<'_>, ::redbdber::logical::CodecErr> {
                <#inner as ::redbdber::logical::Storable>::bytes(&value.#member)
            }

            fn view(
                bytes: &[u8],
            ) -> ::core::result::Result<Self::View<'_>, ::redbdber::logical::CodecErr> {
                <#inner as ::redbdber::logical::Storable>::view(bytes)
            }

            fn to_owned(
                view: Self::View<'_>,
            ) -> ::core::result::Result<Self::Owned, ::redbdber::logical::CodecErr> {
                let field = <#inner as ::redbdber::logical::Storable>::to_owned(view)?;
                ::core::result::Result::Ok(#construct)
            }
        }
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
                "redbdber newtype mode does not support unions",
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
) -> Result<TokenStream2, Error> {
    match (&input.data, ordering) {
        (Data::Struct(data), ResolvedOrdering::Struct(ordering)) => {
            expand_struct_archived_ord(input, data, ordering)
        }
        (Data::Enum(data), ResolvedOrdering::Enum { variants, fields }) => {
            expand_enum_archived_ord(input, data, variants, fields)
        }
        (Data::Union(_), ResolvedOrdering::Union) => Err(Error::new_spanned(
            &input.ident,
            "ordering cannot be derived for unions",
        )),
        _ => unreachable!("resolved ordering shape matches the source item"),
    }
}

fn expand_struct_archived_ord(
    input: &DeriveInput,
    data: &DataStruct,
    ordering: &ResolvedGroup,
) -> Result<TokenStream2, Error> {
    let name = &input.ident;
    let visibility = &input.vis;
    let hidden = format_ident!("__redbdber_archived_ord_{}", name);
    let fields = &data.fields;
    let types = fields
        .iter()
        .map(|field| field.ty.clone())
        .collect::<Vec<_>>();
    debug_assert_eq!(types.len(), ordering.children.len());

    // Resolve compared field types at the annotated item's scope before
    // referring to them from the generated child module.
    let aliases = types
        .iter()
        .enumerate()
        .map(|(index, ty)| {
            format_ident!(
                "__redbdber_archived_ord_{}_Field{}",
                name,
                index,
                span = ty.span()
            )
        })
        .collect::<Vec<_>>();
    let alias_items = types
        .iter()
        .zip(aliases.iter())
        .enumerate()
        .filter(|(index, _)| !ordering.is_payload(*index))
        .map(|(_, (ty, alias))| {
            quote_spanned! {ty.span()=>
                #[doc(hidden)]
                #[allow(dead_code, non_camel_case_types, private_interfaces)]
                #visibility type #alias = #ty;
            }
        })
        .collect::<Vec<_>>();
    let compared_aliases = aliases
        .iter()
        .enumerate()
        .filter(|(index, _)| !ordering.is_payload(*index))
        .map(|(_, alias)| alias.clone())
        .collect::<Vec<_>>();
    let cmp_bounds = archived_ord_where(&compared_aliases);
    let archived_cmp_body =
        archived_member_chain(fields, ordering, &aliases, quote!(left), quote!(right));

    Ok(quote! {
        #( #alias_items )*

        #[doc(hidden)]
        #[allow(
            dead_code,
            non_snake_case,
            private_bounds,
            private_interfaces,
            unreachable_patterns
        )]
        #visibility mod #hidden {
            impl ::redbdber::__private::ArchivedOrd for super::#name
            #cmp_bounds
            {
                fn cmp_archived_field(
                    left: &::redbdber::__private::rkyv::Archived<Self>,
                    right: &::redbdber::__private::rkyv::Archived<Self>,
                ) -> ::core::cmp::Ordering {
                    #archived_cmp_body
                }
            }
        }
    })
}

fn expand_enum_archived_ord(
    input: &DeriveInput,
    data: &DataEnum,
    variant_ordering: &ResolvedGroup,
    field_ordering: &[ResolvedGroup],
) -> Result<TokenStream2, Error> {
    debug_assert_eq!(data.variants.len(), variant_ordering.children.len());
    debug_assert_eq!(data.variants.len(), field_ordering.len());

    let name = &input.ident;
    let visibility = &input.vis;
    let hidden = format_ident!("__redbdber_archived_ord_{}", name);
    let rkyv = rkyv_path();
    // Resolve compared field types at the annotated item's scope before
    // referring to them from the generated child module.
    let variant_aliases = data
        .variants
        .iter()
        .enumerate()
        .map(|(variant_index, variant)| {
            variant
                .fields
                .iter()
                .enumerate()
                .map(|(field_index, field)| {
                    format_ident!(
                        "__redbdber_archived_ord_{}_Variant{}_Field{}",
                        name,
                        variant_index,
                        field_index,
                        span = field.ty.span()
                    )
                })
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();

    let mut alias_items = Vec::new();
    let mut compared_aliases = Vec::new();
    for ((variant, aliases), ordering) in data
        .variants
        .iter()
        .zip(variant_aliases.iter())
        .zip(field_ordering.iter())
    {
        debug_assert_eq!(variant.fields.len(), ordering.children.len());

        for (index, (field, alias)) in variant.fields.iter().zip(aliases.iter()).enumerate() {
            if ordering.is_payload(index) {
                continue;
            }

            let ty = &field.ty;
            alias_items.push(quote_spanned! {ty.span()=>
                #[doc(hidden)]
                #[allow(dead_code, non_camel_case_types, private_interfaces)]
                #visibility type #alias = #ty;
            });
            compared_aliases.push(alias.clone());
        }
    }

    let cmp_bounds = archived_ord_where(&compared_aliases);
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
                Fields::Unit => quote! { Archived::#variant_name => #rank, },
                Fields::Unnamed(_) => quote! { Archived::#variant_name(..) => #rank, },
                Fields::Named(_) => quote! { Archived::#variant_name { .. } => #rank, },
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
        .map(|((variant, ordering), aliases)| archived_variant_arm(variant, ordering, aliases))
        .collect::<Vec<_>>();
    let archived_cmp_body = if data.variants.is_empty() {
        quote! {
            let _ = (left, right);
            ::core::cmp::Ordering::Equal
        }
    } else {
        quote! {
            type Archived = #rkyv::Archived<super::#name>;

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
        #( #alias_items )*

        #[doc(hidden)]
        #[allow(
            dead_code,
            non_snake_case,
            private_bounds,
            private_interfaces,
            unreachable_patterns
        )]
        #visibility mod #hidden {
            impl ::redbdber::__private::ArchivedOrd for super::#name
            #cmp_bounds
            {
                fn cmp_archived_field(
                    left: &::redbdber::__private::rkyv::Archived<Self>,
                    right: &::redbdber::__private::rkyv::Archived<Self>,
                ) -> ::core::cmp::Ordering {
                    #archived_cmp_body
                }
            }
        }
    })
}

fn archived_member_chain(
    fields: &Fields,
    ordering: &ResolvedGroup,
    aliases: &[Ident],
    left: TokenStream2,
    right: TokenStream2,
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
                match <super::#alias as ::redbdber::__private::ArchivedOrd>::cmp_archived_field(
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
                match <super::#alias as ::redbdber::__private::ArchivedOrd>::cmp_archived_field(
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
) -> TokenStream2 {
    let variant_name = &variant.ident;
    debug_assert_eq!(variant.fields.len(), ordering.children.len());
    debug_assert_eq!(variant.fields.len(), aliases.len());

    match &variant.fields {
        Fields::Unit => quote! {
            (Archived::#variant_name, Archived::#variant_name) => {
                ::core::cmp::Ordering::Equal
            }
        },
        Fields::Unnamed(fields) => {
            let left = (0..fields.unnamed.len())
                .map(|index| format_ident!("__redbdber_left_{index}"))
                .collect::<Vec<_>>();
            let right = (0..fields.unnamed.len())
                .map(|index| format_ident!("__redbdber_right_{index}"))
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
            let comparison = archived_binding_chain(ordering, aliases, &left, &right);

            quote! {
                (
                    Archived::#variant_name( #( #left_pattern ),* ),
                    Archived::#variant_name( #( #right_pattern ),* ),
                ) => {
                    #comparison
                }
            }
        }
        Fields::Named(fields) => {
            let left = (0..fields.named.len())
                .map(|index| format_ident!("__redbdber_left_{index}"))
                .collect::<Vec<_>>();
            let right = (0..fields.named.len())
                .map(|index| format_ident!("__redbdber_right_{index}"))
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
            let comparison = archived_binding_chain(ordering, aliases, &left, &right);

            quote! {
                (
                    Archived::#variant_name { #( #left_pattern, )* #left_rest },
                    Archived::#variant_name { #( #right_pattern, )* #right_rest },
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

fn archived_ord_where(aliases: &[Ident]) -> TokenStream2 {
    if aliases.is_empty() {
        return TokenStream2::new();
    }

    let predicates = aliases.iter().map(|alias| {
        quote_spanned! {alias.span()=>
            super::#alias: ::redbdber::__private::ArchivedOrd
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

fn collect_member_types(input: &DeriveInput) -> Result<Vec<Type>, Error> {
    let mut types = Vec::new();

    let mut push_fields = |fields: &Fields| {
        for field in fields {
            types.push(field.ty.clone());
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
    reject_alignment_overrides(input)?;
    Ok(())
}

fn validate_newtype_shape(input: &DeriveInput) -> Result<(), Error> {
    reject_unions(input)?;
    reject_lifetimes(input)?;
    reject_newtype_type_generics(input)?;
    reject_newtype_const_generics(input)?;
    collect_newtype_field(input)?;
    Ok(())
}

fn validate_common_shape(input: &DeriveInput) -> Result<(), Error> {
    reject_unions(input)?;
    reject_lifetimes(input)?;
    reject_custom_rkyv_attrs(input)?;
    Ok(())
}

fn reject_unions(input: &DeriveInput) -> Result<(), Error> {
    if matches!(input.data, Data::Union(_)) {
        return Err(Error::new_spanned(
            &input.ident,
            "redbdber does not support unions",
        ));
    }

    Ok(())
}

fn reject_lifetimes(input: &DeriveInput) -> Result<(), Error> {
    if let Some(lifetime) = input.generics.lifetimes().next() {
        return Err(Error::new_spanned(
            lifetime,
            "redbdber payloads with lifetime parameters are not supported",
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
            "redbdber newtype mode does not support generic type parameters",
        ));
    }

    Ok(())
}

fn reject_newtype_const_generics(input: &DeriveInput) -> Result<(), Error> {
    if let Some(param) = input.generics.const_params().next() {
        return Err(Error::new_spanned(
            param,
            "redbdber newtype mode does not support const generic parameters",
        ));
    }

    Ok(())
}

fn reject_alignment_overrides(input: &DeriveInput) -> Result<(), Error> {
    for attr in &input.attrs {
        if !attr.path().is_ident("repr") {
            continue;
        }

        attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("align") {
                return Err(
                    meta.error("#[repr(align(...))] is not supported on redbdber rkyv payloads")
                );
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
        if attr.path().is_ident("rkyv") {
            return Err(Error::new_spanned(
                attr,
                "custom `#[rkyv(...)]` attributes are not supported on redbdber payloads",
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

fn derive_rkyv_path() -> TokenStream2 {
    quote!(::redbdber::__private::rkyv)
}

fn rkyv_path() -> TokenStream2 {
    quote!(::redbdber::__private::rkyv)
}
