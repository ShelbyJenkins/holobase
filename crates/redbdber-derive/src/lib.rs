//! redbdber-derive - storage and key derivation macros
//! ====================================================
//!
//! `#[redbdber::value]` derives rkyv storage, admission, and `Storable` for a
//! logical root. `#[redbdber::value(newtype)]` defines a nominal transparent
//! storage wrapper around one existing owned `Storable` root. Newtype mode does
//! not use rkyv for the wrapper, and its wrapper identifier is part of
//! `STORAGE_ID` even though its bytes, view, owned conversion, and fixed width
//! are delegated to the inner root.
//!
//! `#[redbdber::key]` derives storage, a persistent recursive ordering schema,
//! archived comparison, and root key comparison. Fields compare ascending in
//! declaration order unless annotated with a local numeric position, `desc`,
//! or `payload`. Enum variants accept numeric positions only. Once one
//! participating child in a sibling group has a position, every participating
//! child in that group must have a unique position covering the complete local
//! range. The key macro consumes these helpers before emitting rkyv derives.
//! `#[redbdber::key(newtype)]` applies the same nominal transparent storage and
//! delegates `ORDER_ID` and root comparison to the inner key. It does not
//! archive the wrapper or make it a recursively participating archived field.
//!
//! `STORAGE_ID` encodes exactly what is stored. `ORDER_ID` encodes exactly what
//! is compared. They intentionally diverge when stored fields are excluded
//! with `payload` or when comparison order differs from declaration order.
//! Payload fields remain in `STORAGE_ID` but are absent from `ORDER_ID`, while
//! a permutation leaves declaration order in `STORAGE_ID` and records resolved
//! comparison order in `ORDER_ID`. Persistent compatibility requires both
//! identities.
//!
//! Fields marked `#[redbdber(payload)]` are serialized but excluded from
//! ordering. Values that differ only in payload fields compare equal and are
//! the same logical key or multimap member. Payload fields are primarily useful
//! for storing non-identity data on multimap members, which have no separate
//! value column. Ordinary tables should place non-identifying data in the value
//! column when possible because key payload read-back is indeterminate.
//!
//! Ordinary `#[redbdber::key]` accepts ordering helpers. Newtype mode requires
//! exactly one owned root field and does not accept ordering helpers.
//! `#[redbdber::value]`, `#[redbdber::value(newtype)]`, and `RkyvAdmitted`
//! reject ordering helpers as well.

use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote, quote_spanned};
use syn::{
    Data, DataEnum, DataStruct, DeriveInput, Error, Fields, Ident, Token, Type, parse::Parser,
    parse_macro_input, punctuated::Punctuated, spanned::Spanned,
};

#[proc_macro_attribute]
pub fn value(args: TokenStream, item: TokenStream) -> TokenStream {
    let input = parse_macro_input!(item as DeriveInput);
    if let Err(error) =
        ResolvedOrdering::reject_helpers(&input, "ordering helpers require #[redbdber::key]")
    {
        return error.into_compile_error().into();
    }

    let newtype = match parse_newtype_mode(args.into(), "value") {
        Ok(newtype) => newtype,
        Err(error) => return error.into_compile_error().into(),
    };

    let expansion = if newtype {
        expand_newtype_value(&input)
    } else {
        expand_value(&input)
    };

    expansion.unwrap_or_else(Error::into_compile_error).into()
}

/// Derives storage and structural ordering for a redb key or multimap member.
///
/// Fields compare ascending in declaration order by default. Use
/// `#[redbdber(N)]` for local precedence, `#[redbdber(desc)]` to reverse one
/// complete child order, and `#[redbdber(payload)]` to store a field without
/// including it in logical identity. Enum variants accept only numeric
/// precedence. Numeric positions are exhaustive within their immediate group
/// of participating fields or variants.
///
/// Fields marked `payload` are serialized but excluded from ordering. Values
/// that differ only in payload fields compare equal and are the same logical
/// key or multimap member, so adding `payload` changes logical identity.
/// Payload is primarily useful for multimap members because a member has no
/// separate value column for non-identifying data. Ordinary tables should put
/// non-identifying data in the value column when possible; key payload read-back
/// is indeterminate.
///
/// `STORAGE_ID` encodes exactly what is stored. `ORDER_ID` encodes exactly what
/// is compared. A payload field remains in `STORAGE_ID` and is absent from
/// `ORDER_ID`. A comparison permutation leaves declaration order in
/// `STORAGE_ID` and records resolved comparison order in `ORDER_ID`. Persistent
/// compatibility requires both identities.
///
/// Ordering helpers are accepted only by ordinary `#[redbdber::key]` and are
/// rejected by newtype mode, `#[redbdber::value]`, and `RkyvAdmitted`.
///
/// ```ignore
/// #[redbdber::key]
/// struct EventKey {
///     #[redbdber(1)]
///     id: u64,
///
///     #[redbdber(0, desc)]
///     created_at: u64,
///
///     #[redbdber(payload)]
///     cached_display: String,
/// }
/// ```
///
/// This key compares `created_at` descending, then `id` ascending.
/// `cached_display` remains stored, but differences in that field do not create
/// distinct logical keys.
///
/// `#[redbdber::key(newtype)]` instead defines a nominal transparent root
/// wrapper around exactly one owned key field. It delegates storage encoding
/// and root comparison to that field. The wrapper identifier remains part of
/// `STORAGE_ID`, while `ORDER_ID` is the inner key's identity because the
/// wrapper does not alter comparison. The wrapper is not archived and does not
/// implement archived-field comparison, so it cannot participate recursively
/// inside an ordinary archived key. Newtype mode does not accept ordering
/// helper attributes.
#[proc_macro_attribute]
pub fn key(args: TokenStream, item: TokenStream) -> TokenStream {
    let newtype = match parse_newtype_mode(args.into(), "key") {
        Ok(newtype) => newtype,
        Err(error) => return error.into_compile_error().into(),
    };

    let mut input = parse_macro_input!(item as DeriveInput);
    let expansion = if newtype {
        if let Err(error) = ResolvedOrdering::reject_helpers(
            &input,
            "`#[redbdber::key(newtype)]` delegates ordering and does not accept ordering helper \
             attributes",
        ) {
            return error.into_compile_error().into();
        }

        expand_newtype_key(&input)
    } else {
        let ordering = match ResolvedOrdering::take(&mut input) {
            Ok(ordering) => ordering,
            Err(error) => return error.into_compile_error().into(),
        };

        expand_key(&input, &ordering)
    };

    expansion.unwrap_or_else(Error::into_compile_error).into()
}

#[proc_macro_derive(RkyvAdmitted, attributes(rkyv, redbdber))]
pub fn derive_rkyv_admitted(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    if let Err(error) =
        ResolvedOrdering::reject_helpers(&input, "ordering helpers require #[redbdber::key]")
    {
        return error.into_compile_error().into();
    }

    expand_rkyv_admitted(&input)
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

fn parse_newtype_mode(args: TokenStream2, attribute: &'static str) -> Result<bool, Error> {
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
                    format!("`#[redbdber::{attribute}]` accepts no argument or `newtype`"),
                ));
            }
        }
    }

    Ok(newtype)
}

struct ResolvedChild {
    declaration_index: usize,
    position: Option<(usize, proc_macro2::Span)>,
    desc: Option<proc_macro2::Span>,
    payload: Option<proc_macro2::Span>,
    span: proc_macro2::Span,
}

struct ResolvedGroup {
    children: Vec<ResolvedChild>,
    comparison_order: Vec<usize>,
}

enum ResolvedOrdering {
    Struct(ResolvedGroup),
    Enum {
        variants: ResolvedGroup,
        payloads: Vec<ResolvedGroup>,
    },
    Union,
}

impl ResolvedChild {
    fn take_field(declaration_index: usize, field: &mut syn::Field) -> Result<Self, Error> {
        let span = field.span();
        Self::take(&mut field.attrs, declaration_index, span, true, true)
    }

    fn take_variant(declaration_index: usize, variant: &mut syn::Variant) -> Result<Self, Error> {
        let span = variant.span();
        Self::take(&mut variant.attrs, declaration_index, span, false, false)
    }

    fn take(
        attributes: &mut Vec<syn::Attribute>,
        declaration_index: usize,
        span: proc_macro2::Span,
        desc_permitted: bool,
        payload_permitted: bool,
    ) -> Result<Self, Error> {
        let mut child = Self {
            declaration_index,
            position: None,
            desc: None,
            payload: None,
            span,
        };
        let mut retained = Vec::with_capacity(attributes.len());

        for attribute in core::mem::take(attributes) {
            if !attribute.path().is_ident("redbdber") {
                retained.push(attribute);
                continue;
            }

            if !matches!(&attribute.meta, syn::Meta::List(_)) {
                return Err(Error::new_spanned(
                    attribute,
                    "`#[redbdber(...)]` requires a position, `desc`, or `payload`",
                ));
            }

            let arguments =
                attribute.parse_args_with(Punctuated::<syn::Expr, Token![,]>::parse_terminated)?;

            if arguments.is_empty() {
                return Err(Error::new_spanned(
                    attribute,
                    "`#[redbdber(...)]` requires a position, `desc`, or `payload`",
                ));
            }

            for argument in arguments {
                match &argument {
                    syn::Expr::Lit(syn::ExprLit {
                        lit: syn::Lit::Int(literal),
                        ..
                    }) => {
                        let position = if literal.suffix().is_empty() {
                            literal.base10_parse::<usize>().ok()
                        } else {
                            None
                        };
                        let Some(position) = position else {
                            return Err(Error::new(
                                literal.span(),
                                "ordering positions must be unsuffixed nonnegative integer \
                                 literals representable as `usize`",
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
                    syn::Expr::Path(path) if path.qself.is_none() && path.path.is_ident("desc") => {
                        if !desc_permitted {
                            return Err(Error::new_spanned(
                                argument,
                                "`desc` applies to fields, not enum variants",
                            ));
                        }

                        if let Some(first_span) = child.desc {
                            let mut error =
                                Error::new_spanned(&argument, "duplicate `desc` on this child");
                            error.combine(Error::new(
                                first_span,
                                "the first `desc` was specified here",
                            ));
                            return Err(error);
                        }

                        child.desc = Some(argument.span());
                    }
                    syn::Expr::Path(path)
                        if path.qself.is_none() && path.path.is_ident("payload") =>
                    {
                        if !payload_permitted {
                            return Err(Error::new_spanned(
                                argument,
                                "`payload` applies to fields, not enum variants",
                            ));
                        }

                        if let Some(first_span) = child.payload {
                            let mut error =
                                Error::new_spanned(&argument, "duplicate `payload` on this child");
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
                             representable as `usize`",
                        ));
                    }
                    _ => {
                        let message = if desc_permitted || payload_permitted {
                            "ordering helpers accept an integer position, `desc`, or `payload`"
                        } else {
                            "enum variant ordering helpers accept only an integer position"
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

        if let (Some(desc_span), Some(payload_span)) = (child.desc, child.payload) {
            let mut error = Error::new(
                payload_span,
                "`payload` fields are stored but are not part of ordering and cannot also be \
                 descending",
            );
            error.combine(Error::new(desc_span, "`desc` was specified here"));
            return Err(error);
        }

        debug_assert!(
            attributes
                .iter()
                .all(|attribute| !attribute.path().is_ident("redbdber")),
            "resolved child attributes must not retain #[redbdber(...)] ordering helpers"
        );

        Ok(child)
    }
}

impl ResolvedGroup {
    fn fields(fields: &mut Fields) -> Result<Self, Error> {
        let children = match fields {
            Fields::Named(fields) => fields
                .named
                .iter_mut()
                .enumerate()
                .map(|(index, field)| ResolvedChild::take_field(index, field))
                .collect::<Result<Vec<_>, _>>()?,
            Fields::Unnamed(fields) => fields
                .unnamed
                .iter_mut()
                .enumerate()
                .map(|(index, field)| ResolvedChild::take_field(index, field))
                .collect::<Result<Vec<_>, _>>()?,
            Fields::Unit => Vec::new(),
        };

        Self::resolve(children, false)
    }

    fn variants(variants: &mut Punctuated<syn::Variant, Token![,]>) -> Result<Self, Error> {
        let children = variants
            .iter_mut()
            .enumerate()
            .map(|(index, variant)| ResolvedChild::take_variant(index, variant))
            .collect::<Result<Vec<_>, _>>()?;

        Self::resolve(children, true)
    }

    fn resolve(children: Vec<ResolvedChild>, variants: bool) -> Result<Self, Error> {
        let participating_count = children
            .iter()
            .filter(|child| child.payload.is_none())
            .count();
        let ranked = children
            .iter()
            .filter(|child| child.payload.is_none())
            .any(|child| child.position.is_some());

        let comparison_order = if ranked {
            if let Some(child) = children
                .iter()
                .find(|child| child.payload.is_none() && child.position.is_none())
            {
                let message = if variants {
                    "once one variant has a position, every variant must have one"
                } else {
                    "once one field in this group has a position, every ordering field must have \
                     one"
                };
                return Err(Error::new(child.span, message));
            }

            let mut positions = vec![None; participating_count];
            for child in children.iter().filter(|child| child.payload.is_none()) {
                let (position, position_span) = child
                    .position
                    .expect("ranked participating child has a position");

                if position >= participating_count {
                    return Err(Error::new(
                        position_span,
                        "ordering positions must be a unique permutation of 0..N",
                    ));
                }

                if let Some((_, first_span)) = positions[position] {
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

                positions[position] = Some((child.declaration_index, position_span));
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
            children
                .iter()
                .filter(|child| child.payload.is_none())
                .map(|child| child.declaration_index)
                .collect()
        };

        let group = Self {
            children,
            comparison_order,
        };

        #[cfg(debug_assertions)]
        group.debug_assert_resolved(ranked);

        Ok(group)
    }

    #[cfg(debug_assertions)]
    fn debug_assert_resolved(&self, ranked: bool) {
        debug_assert!(
            self.children
                .iter()
                .enumerate()
                .all(|(declaration_index, child)| { child.declaration_index == declaration_index }),
            "resolved children must remain in declaration order; only comparison_order may \
             permute them"
        );

        let participating = self
            .children
            .iter()
            .filter(|child| child.payload.is_none())
            .map(|child| child.declaration_index)
            .collect::<Vec<_>>();

        debug_assert_eq!(
            self.comparison_order.len(),
            participating.len(),
            "resolved comparison order must contain every non-payload child exactly once"
        );

        let mut seen = vec![false; self.children.len()];

        for &declaration_index in &self.comparison_order {
            debug_assert!(
                declaration_index < self.children.len(),
                "resolved comparison order must contain only in-range declaration indices"
            );
            debug_assert!(
                !seen[declaration_index],
                "resolved comparison order must not contain duplicate declaration indices"
            );

            seen[declaration_index] = true;

            debug_assert!(
                self.children[declaration_index].payload.is_none(),
                "resolved comparison order must exclude payload children"
            );
        }

        if ranked {
            for (position, &declaration_index) in self.comparison_order.iter().enumerate() {
                debug_assert_eq!(
                    self.children[declaration_index]
                        .position
                        .map(|(position, _)| position),
                    Some(position),
                    "ranked comparison order must place each child at its declared position"
                );
            }
        } else {
            debug_assert_eq!(
                self.comparison_order, participating,
                "unranked comparison order must preserve declaration order for non-payload \
                 children"
            );
        }
    }

    fn schema(&self, fields: &Fields, aliases: &[Ident], unit_variant: bool) -> TokenStream2 {
        debug_assert_eq!(fields.len(), aliases.len());

        match fields {
            Fields::Unit if unit_variant => quote! {
                &::redbdber::__private::OrderSchema::Leaf("unit")
            },
            Fields::Unit => quote! {
                &::redbdber::__private::OrderSchema::Fields(&[])
            },
            Fields::Named(named) => {
                let entries = self.comparison_order.iter().map(|&declaration_index| {
                    let field = &named.named[declaration_index];
                    let name = field
                        .ident
                        .as_ref()
                        .expect("named field has an ident")
                        .to_string();
                    let schema = self.child_schema(declaration_index, &aliases[declaration_index]);
                    quote! {
                        ::redbdber::__private::OrderField {
                            name: #name,
                            schema: #schema,
                        }
                    }
                });
                quote! {
                    &::redbdber::__private::OrderSchema::Fields(&[ #( #entries ),* ])
                }
            }
            Fields::Unnamed(unnamed) => {
                let complete_declaration_order = self.comparison_order.len()
                    == unnamed.unnamed.len()
                    && self
                        .comparison_order
                        .iter()
                        .enumerate()
                        .all(|(index, &declaration_index)| index == declaration_index);

                if complete_declaration_order {
                    let schemas = self.comparison_order.iter().map(|&declaration_index| {
                        self.child_schema(declaration_index, &aliases[declaration_index])
                    });
                    quote! {
                        &::redbdber::__private::OrderSchema::Tuple(&[ #( #schemas ),* ])
                    }
                } else {
                    let fields = self.comparison_order.iter().map(|&declaration_index| {
                        let schema =
                            self.child_schema(declaration_index, &aliases[declaration_index]);
                        quote! {
                            ::redbdber::__private::OrderTupleField {
                                index: #declaration_index,
                                schema: #schema,
                            }
                        }
                    });
                    quote! {
                        &::redbdber::__private::OrderSchema::IndexedTuple(&[ #( #fields ),* ])
                    }
                }
            }
        }
    }

    fn child_schema(&self, declaration_index: usize, alias: &Ident) -> TokenStream2 {
        let schema = quote! {
            <super::#alias as ::redbdber::logical::Orderable>::ORDER_SCHEMA
        };

        if self.children[declaration_index].desc.is_some() {
            quote! {
                &::redbdber::__private::OrderSchema::Desc(#schema)
            }
        } else {
            schema
        }
    }

    fn ordered_aliases(&self, aliases: &[Ident]) -> Vec<Ident> {
        self.comparison_order
            .iter()
            .map(|&declaration_index| aliases[declaration_index].clone())
            .collect()
    }

    fn archived_member_chain(
        &self,
        fields: &Fields,
        aliases: &[Ident],
        left: TokenStream2,
        right: TokenStream2,
    ) -> TokenStream2 {
        let comparisons = self.comparison_order.iter().map(|&declaration_index| {
            let member = Self::member(fields, declaration_index);
            let alias = &aliases[declaration_index];
            let comparison = quote! {
                <super::#alias as ::redbdber::__private::ArchivedOrd>::cmp_archived_field(
                    &#left.#member,
                    &#right.#member,
                )
            };
            let comparison = if self.children[declaration_index].desc.is_some() {
                quote! { #comparison.reverse() }
            } else {
                comparison
            };

            quote! {
                match #comparison {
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
        &self,
        aliases: &[Ident],
        left: &[Ident],
        right: &[Ident],
    ) -> TokenStream2 {
        let comparisons = self.comparison_order.iter().map(|&declaration_index| {
            let alias = &aliases[declaration_index];
            let left = &left[declaration_index];
            let right = &right[declaration_index];
            let comparison = quote! {
                <super::#alias as ::redbdber::__private::ArchivedOrd>::cmp_archived_field(
                    #left,
                    #right,
                )
            };
            let comparison = if self.children[declaration_index].desc.is_some() {
                quote! { #comparison.reverse() }
            } else {
                comparison
            };

            quote! {
                match #comparison {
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

    fn archived_variant_arm(&self, variant: &syn::Variant, aliases: &[Ident]) -> TokenStream2 {
        let variant_name = &variant.ident;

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
                    if self.children[index].payload.is_some() {
                        quote! { _ }
                    } else {
                        quote! { #binding }
                    }
                });
                let right_pattern = right.iter().enumerate().map(|(index, binding)| {
                    if self.children[index].payload.is_some() {
                        quote! { _ }
                    } else {
                        quote! { #binding }
                    }
                });
                let comparison = self.archived_binding_chain(aliases, &left, &right);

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
                let left_pattern = self.comparison_order.iter().map(|&declaration_index| {
                    let field_name = fields.named[declaration_index]
                        .ident
                        .as_ref()
                        .expect("named field has an ident");
                    let binding = &left[declaration_index];
                    quote! { #field_name: #binding }
                });
                let right_pattern = self.comparison_order.iter().map(|&declaration_index| {
                    let field_name = fields.named[declaration_index]
                        .ident
                        .as_ref()
                        .expect("named field has an ident");
                    let binding = &right[declaration_index];
                    quote! { #field_name: #binding }
                });
                let omitted_fields = self.comparison_order.len() < fields.named.len();
                let left_rest = omitted_fields.then(|| quote! { .. });
                let right_rest = omitted_fields.then(|| quote! { .. });
                let comparison = self.archived_binding_chain(aliases, &left, &right);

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
            .expect("resolved declaration index is in range");
        match &field.ident {
            Some(name) => syn::Member::Named(name.clone()),
            None => syn::Member::Unnamed(syn::Index {
                index: declaration_index as u32,
                span: field.span(),
            }),
        }
    }
}

impl ResolvedOrdering {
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

    fn take(input: &mut DeriveInput) -> Result<Self, Error> {
        if let Some(attribute) = input
            .attrs
            .iter()
            .find(|attribute| attribute.path().is_ident("redbdber"))
        {
            return Err(Error::new_spanned(
                attribute,
                "ordering helper attributes apply to fields and enum variants, not the key item",
            ));
        }

        match &mut input.data {
            Data::Struct(data) => Ok(Self::Struct(ResolvedGroup::fields(&mut data.fields)?)),
            Data::Enum(data) => {
                let mut payloads = Vec::with_capacity(data.variants.len());
                for variant in &mut data.variants {
                    payloads.push(ResolvedGroup::fields(&mut variant.fields)?);
                }

                let variants = ResolvedGroup::variants(&mut data.variants)?;
                debug_assert_eq!(payloads.len(), variants.children.len());

                Ok(Self::Enum { variants, payloads })
            }
            Data::Union(_) => Ok(Self::Union),
        }
    }
}

// ------------------------------------------------------------------------- //
// Top-level expansions
// ------------------------------------------------------------------------- //

fn expand_value(input: &DeriveInput) -> Result<TokenStream2, Error> {
    validate_admitted_shape(input)?;

    let item = input;
    let derive_rkyv = derive_rkyv_path();
    let admission = expand_admission_items(input)?;
    let storable = expand_storable_impl(input);

    Ok(quote! {
        #[derive(#derive_rkyv::Archive, #derive_rkyv::Serialize, #derive_rkyv::Deserialize)]
        #[rkyv(crate = #derive_rkyv)]
        #item

        #admission

        #storable
    })
}

fn expand_key(input: &DeriveInput, ordering: &ResolvedOrdering) -> Result<TokenStream2, Error> {
    let value = expand_value(input)?;
    let ordering = expand_ordering_impls(input, ordering)?;

    Ok(quote! {
        #value

        #ordering
    })
}

fn expand_newtype_value(input: &DeriveInput) -> Result<TokenStream2, Error> {
    validate_newtype_shape(input)?;

    let item = input;
    let storable = expand_newtype_storable_impl(input)?;

    Ok(quote! {
        #item

        #storable
    })
}

fn expand_newtype_key(input: &DeriveInput) -> Result<TokenStream2, Error> {
    let value = expand_newtype_value(input)?;
    let ordering = expand_newtype_ordering_impls(input)?;

    Ok(quote! {
        #value

        #ordering
    })
}

fn expand_rkyv_admitted(input: &DeriveInput) -> Result<TokenStream2, Error> {
    validate_admitted_shape(input)?;
    expand_admission_items(input)
}

// ------------------------------------------------------------------------- //
// Admission items: SCHEMA + STRUCTURE_CHECK + eager witnesses
// ------------------------------------------------------------------------- //

fn expand_admission_items(input: &DeriveInput) -> Result<TokenStream2, Error> {
    let name = &input.ident;
    let schema = storage_schema_tokens(&input.data)?;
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
            const SCHEMA: &'static ::redbdber::logical::StorageSchema = #schema;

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
// Storage schema construction
// ------------------------------------------------------------------------- //

fn storage_schema_tokens(data: &Data) -> Result<TokenStream2, Error> {
    match data {
        Data::Struct(data) => Ok(struct_storage_schema(&data.fields)),
        Data::Enum(data) => {
            let variants = data.variants.iter().map(|variant| {
                let name = variant.ident.to_string();
                let payload = variant_storage_schema(&variant.fields);
                quote! {
                    ::redbdber::logical::StorageVariant { name: #name, schema: #payload }
                }
            });

            Ok(quote! {
                &::redbdber::logical::StorageSchema::Variants(&[ #( #variants ),* ])
            })
        }
        Data::Union(_) => Err(Error::new(
            union_span(data),
            "redbdber does not support unions",
        )),
    }
}

fn struct_storage_schema(fields: &Fields) -> TokenStream2 {
    match fields {
        Fields::Named(named) => {
            let entries = named.named.iter().map(|field| {
                let name = field
                    .ident
                    .as_ref()
                    .expect("named field has an ident")
                    .to_string();
                let ty = &field.ty;
                quote! {
                    ::redbdber::logical::StorageField {
                        name: #name,
                        schema: <#ty as ::redbdber::logical::RkyvAdmitted>::SCHEMA,
                    }
                }
            });
            quote! {
                &::redbdber::logical::StorageSchema::Fields(&[ #( #entries ),* ])
            }
        }
        Fields::Unnamed(unnamed) => {
            let entries = unnamed.unnamed.iter().map(|field| {
                let ty = &field.ty;
                quote! {
                    <#ty as ::redbdber::logical::RkyvAdmitted>::SCHEMA
                }
            });
            quote! {
                &::redbdber::logical::StorageSchema::Tuple(&[ #( #entries ),* ])
            }
        }
        Fields::Unit => quote! {
            &::redbdber::logical::StorageSchema::Fields(&[])
        },
    }
}

fn variant_storage_schema(fields: &Fields) -> TokenStream2 {
    match fields {
        Fields::Unit => quote! {
            &::redbdber::logical::StorageSchema::Leaf("unit")
        },
        _ => struct_storage_schema(fields),
    }
}

// ------------------------------------------------------------------------- //
// Storable implementations
// ------------------------------------------------------------------------- //

fn expand_storable_impl(input: &DeriveInput) -> TokenStream2 {
    let name = &input.ident;
    let rkyv = rkyv_path();

    quote! {
        impl ::redbdber::logical::Storable for #name {
            const STORAGE_SCHEMA: &'static ::redbdber::logical::StorageSchema =
                <#name as ::redbdber::logical::RkyvAdmitted>::SCHEMA;

            type Input = #name;
            type Owned = #name;
            type View<'a> = &'a <#name as #rkyv::Archive>::Archived;
            type Bytes<'a> = #rkyv::util::AlignedVec;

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
            const STORAGE_SCHEMA: &'static ::redbdber::logical::StorageSchema =
                &::redbdber::logical::StorageSchema::Newtype(
                    #storage_name,
                    <#inner as ::redbdber::logical::Storable>::STORAGE_SCHEMA,
                );

            type Input = #name;
            type Owned = #name;
            type View<'a> = <#inner as ::redbdber::logical::Storable>::View<'a>;
            type Bytes<'a> = <#inner as ::redbdber::logical::Storable>::Bytes<'a>;

            fn fixed_width() -> ::core::option::Option<usize> {
                <#inner as ::redbdber::logical::Storable>::fixed_width()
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
// Declarative ordering implementations
// ------------------------------------------------------------------------- //

fn expand_newtype_ordering_impls(input: &DeriveInput) -> Result<TokenStream2, Error> {
    let name = &input.ident;
    let (inner, _, _) = collect_newtype_field(input)?;

    Ok(quote! {
        impl ::redbdber::logical::Orderable for #name
        where
            #inner: ::redbdber::logical::Orderable,
        {
            const ORDER_SCHEMA: &'static ::redbdber::__private::OrderSchema =
                <#inner as ::redbdber::logical::Orderable>::ORDER_SCHEMA;
        }

        impl ::redbdber::logical::KeyOrd for #name
        where
            #inner: ::redbdber::logical::KeyOrd
                + ::redbdber::logical::Storable<Input = #inner, Owned = #inner>,
        {
            fn cmp_view(
                left: &Self::View<'_>,
                right: &Self::View<'_>,
            ) -> ::core::cmp::Ordering {
                <#inner as ::redbdber::logical::KeyOrd>::cmp_view(left, right)
            }
        }
    })
}

fn expand_ordering_impls(
    input: &DeriveInput,
    ordering: &ResolvedOrdering,
) -> Result<TokenStream2, Error> {
    match (&input.data, ordering) {
        (Data::Struct(data), ResolvedOrdering::Struct(group)) => {
            expand_struct_ordering(input, data, group)
        }
        (Data::Enum(data), ResolvedOrdering::Enum { variants, payloads }) => {
            expand_enum_ordering(input, data, variants, payloads)
        }
        (Data::Union(_), ResolvedOrdering::Union) => Err(Error::new_spanned(
            &input.ident,
            "ordering cannot be derived for unions",
        )),
        _ => unreachable!("resolved ordering shape matches the source item"),
    }
}

fn expand_struct_ordering(
    input: &DeriveInput,
    data: &DataStruct,
    ordering: &ResolvedGroup,
) -> Result<TokenStream2, Error> {
    let name = &input.ident;
    let visibility = &input.vis;
    let hidden = format_ident!("__redbdber_order_{}", name);
    let fields = &data.fields;
    let types = fields
        .iter()
        .map(|field| field.ty.clone())
        .collect::<Vec<_>>();
    // Resolve field types at the annotated item's scope before referring to
    // them from the generated child module.
    let aliases = types
        .iter()
        .enumerate()
        .map(|(index, ty)| {
            format_ident!("__redbdber_order_{}_Field{}", name, index, span = ty.span())
        })
        .collect::<Vec<_>>();
    let alias_items = types
        .iter()
        .zip(aliases.iter())
        .map(|(ty, alias)| {
            quote_spanned! {ty.span()=>
                #[doc(hidden)]
                #[allow(dead_code, non_camel_case_types, private_interfaces)]
                #visibility type #alias = #ty;
            }
        })
        .collect::<Vec<_>>();
    let ordered_aliases = ordering.ordered_aliases(&aliases);
    let schema_bounds = orderable_where(&ordered_aliases);
    let cmp_bounds = archived_ord_where(&ordered_aliases);
    let order_schema = ordering.schema(fields, &aliases, false);
    let archived_cmp_body =
        ordering.archived_member_chain(fields, &aliases, quote!(left), quote!(right));

    let orderable = quote! {
        impl ::redbdber::logical::Orderable for super::#name
        #schema_bounds
        {
            const ORDER_SCHEMA: &'static ::redbdber::__private::OrderSchema = #order_schema;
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
            #orderable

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

            impl ::redbdber::logical::KeyOrd for super::#name
            where
                super::#name: ::redbdber::__private::ArchivedOrd,
            {
                fn cmp_view(
                    left: &Self::View<'_>,
                    right: &Self::View<'_>,
                ) -> ::core::cmp::Ordering {
                    <Self as ::redbdber::__private::ArchivedOrd>::cmp_archived_field(
                        *left,
                        *right,
                    )
                }
            }
        }
    })
}

fn expand_enum_ordering(
    input: &DeriveInput,
    data: &DataEnum,
    variants: &ResolvedGroup,
    payloads: &[ResolvedGroup],
) -> Result<TokenStream2, Error> {
    debug_assert_eq!(data.variants.len(), variants.children.len());
    debug_assert_eq!(data.variants.len(), payloads.len());

    let name = &input.ident;
    let visibility = &input.vis;
    let hidden = format_ident!("__redbdber_order_{}", name);
    let rkyv = rkyv_path();
    // Resolve payload types at the annotated item's scope before referring to
    // them from the generated child module.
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
                        "__redbdber_order_{}_Variant{}_Field{}",
                        name,
                        variant_index,
                        field_index,
                        span = field.ty.span()
                    )
                })
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    let alias_items = data
        .variants
        .iter()
        .zip(variant_aliases.iter())
        .flat_map(|(variant, aliases)| {
            variant
                .fields
                .iter()
                .zip(aliases.iter())
                .map(|(field, alias)| {
                    let ty = &field.ty;
                    quote_spanned! {ty.span()=>
                        #[doc(hidden)]
                        #[allow(dead_code, non_camel_case_types, private_interfaces)]
                        #visibility type #alias = #ty;
                    }
                })
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    let ordered_aliases = payloads
        .iter()
        .zip(variant_aliases.iter())
        .flat_map(|(payload, aliases)| payload.ordered_aliases(aliases))
        .collect::<Vec<_>>();
    let schema_bounds = orderable_where(&ordered_aliases);
    let cmp_bounds = archived_ord_where(&ordered_aliases);
    let schema_variants = variants.comparison_order.iter().map(|&declaration_index| {
        let variant = &data.variants[declaration_index];
        let variant_name = variant.ident.to_string();
        let payload_schema = payloads[declaration_index].schema(
            &variant.fields,
            &variant_aliases[declaration_index],
            true,
        );
        quote! {
            ::redbdber::__private::OrderVariant {
                name: #variant_name,
                schema: #payload_schema,
            }
        }
    });
    let order_schema = quote! {
        &::redbdber::__private::OrderSchema::Variants(&[ #( #schema_variants ),* ])
    };

    let mut rank_by_declaration_index = vec![0usize; data.variants.len()];
    for (rank, &declaration_index) in variants.comparison_order.iter().enumerate() {
        rank_by_declaration_index[declaration_index] = rank;
    }

    #[cfg(debug_assertions)]
    {
        for (declaration_index, &rank) in rank_by_declaration_index.iter().enumerate() {
            debug_assert_eq!(
                variants.comparison_order.get(rank).copied(),
                Some(declaration_index),
                "enum declaration-to-rank map must be the exact inverse of resolved variant order"
            );
        }
    }

    let rank_arms = data
        .variants
        .iter()
        .enumerate()
        .map(|(declaration_index, variant)| {
            let variant_name = &variant.ident;
            let rank = rank_by_declaration_index[declaration_index];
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
        .enumerate()
        .map(|(declaration_index, variant)| {
            payloads[declaration_index]
                .archived_variant_arm(variant, &variant_aliases[declaration_index])
        })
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

    let orderable = quote! {
        impl ::redbdber::logical::Orderable for super::#name
        #schema_bounds
        {
            const ORDER_SCHEMA: &'static ::redbdber::__private::OrderSchema = #order_schema;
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
            #orderable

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

            impl ::redbdber::logical::KeyOrd for super::#name
            where
                super::#name: ::redbdber::__private::ArchivedOrd,
            {
                fn cmp_view(
                    left: &Self::View<'_>,
                    right: &Self::View<'_>,
                ) -> ::core::cmp::Ordering {
                    <Self as ::redbdber::__private::ArchivedOrd>::cmp_archived_field(
                        *left,
                        *right,
                    )
                }
            }
        }
    })
}

fn orderable_where(aliases: &[Ident]) -> TokenStream2 {
    if aliases.is_empty() {
        return TokenStream2::new();
    }

    let predicates = aliases.iter().map(|alias| {
        quote_spanned! {alias.span()=>
            super::#alias: ::redbdber::logical::Orderable
        }
    });

    quote! {
        where
            #( #predicates, )*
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
