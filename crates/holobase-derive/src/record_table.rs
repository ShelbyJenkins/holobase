//! holobase-derive - record tables
//! ================================
//!
//! `record_table!` writes out a table and, if it has indexes, its reader with
//! a function for each of them. A write selects through the same reader.

use super::*;
use proc_macro2::Span;
use syn::{
    Attribute, LitInt, LitStr, Visibility,
    parse::{Parse, ParseStream},
};

pub struct RecordTable {
    docs: Vec<Attribute>,
    key: Type,
    record: Type,
    vis: Visibility,
    name: Ident,
    version: LitInt,
    indexes: Vec<TableIndex>,
}

impl RecordTable {
    pub fn expand(&self) -> Result<TokenStream2, Error> {
        let Self {
            docs,
            key,
            record,
            vis,
            name,
            version,
            indexes,
        } = self;
        let runtime = resolve_runtime_path()?;
        let stored_name = name.unraw().to_string();
        // Only the declared version is a table.
        let table = quote!(#name<#version>);

        let (table_items, index_items) = if indexes.is_empty() {
            let table_items = quote! {
                type Reader = #runtime::logical::RecordReader<Self>;
                type Writer<'write> = #runtime::logical::RecordWriter<'write, Self>;
            };
            let unindexed = quote!(impl #runtime::logical::UnindexedRecordTable for #table {});
            (table_items, unindexed)
        } else {
            let reader = format_ident!("{name}Reader");
            let table_items = quote! {
                type Reader = #reader<#version>;
                type Writer<'write> = #runtime::logical::IndexedRecordWriter<'write, Self>;

                const PHYSICAL_NAME: &'static str =
                    <Self as #runtime::logical::IndexedRecordTable>::INDEXED_PHYSICAL_NAME;
            };
            (table_items, self.expand_indexes(&runtime, &table))
        };

        Ok(quote! {
            #(#docs)*
            #[derive(::core::clone::Clone, ::core::marker::Copy)]
            #vis struct #name<const VERSION: u64>;

            impl #runtime::__private::Sealed for #table {}

            impl #runtime::logical::RecordTable for #table {
                type Key = #key;
                type Record = #record;

                const ID: #runtime::identity::RecordIdentifier<'static> =
                    #runtime::identity::RecordIdentifier::try_new(#stored_name, #version);
                const KEY_SCHEMA_ID: &'static str = #runtime::schema_id!(#key);
                const RECORD_SCHEMA_ID: &'static str = #runtime::schema_id!(#record);

                #table_items
            }

            #index_items

            // Lets `cargo check` report a name or version that is refused.
            const _: &str = <#table as #runtime::logical::RecordTable>::PHYSICAL_NAME;
        })
    }

    fn expand_indexes(&self, runtime: &TokenStream2, table: &TokenStream2) -> TokenStream2 {
        let Self {
            record,
            vis,
            name,
            version,
            indexes,
            ..
        } = self;
        let reader = format_ident!("{name}Reader");
        let reader_doc = format!("`{name}` in a transaction, with a function for each index.");
        // Named after the table, so it cannot hide a type that is used below.
        let tx = format_ident!("{name}Tx");

        let mut specs = TokenStream2::new();
        let mut schema_ids = TokenStream2::new();
        let mut members = TokenStream2::new();
        let mut values = TokenStream2::new();
        let mut writers = TokenStream2::new();
        let mut functions = TokenStream2::new();
        for TableIndex {
            docs,
            field,
            is_unique,
        } in indexes
        {
            // Every token points to the field, and so do the compiler's errors.
            let span = Span::call_site().located_at(field.span());
            let runtime = TokenStream2::from_iter(runtime.clone().into_iter().map(|mut token| {
                token.set_span(span);
                token
            }));
            let field_name = LitStr::new(&field.unraw().to_string(), span);
            let field_name = quote_spanned!(span=> #runtime::__private::tstr::TS!(#field_name));
            let member = format_ident!("{field}_index", span = span);
            let [spec, index, index_reader] = if *is_unique {
                ["unique", "Index", "IndexReader"]
            } else {
                ["multi", "MultimapIndex", "MultimapIndexReader"]
            }
            .map(|name| Ident::new(name, span));

            specs.extend(quote_spanned! {span=>
                #runtime::logical::IndexSpec::#spec::<#field_name>(),
            });
            schema_ids.extend(quote_spanned! {span=>
                impl #runtime::__private::IndexSchemaIdentity<#field_name> for #table {
                    const SCHEMA_ID: &'static str = #runtime::schema_id!(
                        #runtime::__private::FieldValue<#record, #field_name>
                    );
                }
            });
            members.extend(quote_spanned! {span=>
                #member: #runtime::logical::#index<#table, #field_name, #tx>,
            });
            values.extend(quote_spanned! {span=>
                #member: #runtime::logical::#index::new(),
            });
            writers.extend(quote_spanned! {span=>
                &mut self.#member as &mut dyn #runtime::__private::IndexWriter<'write, #table>,
            });
            functions.extend(quote_spanned! {span=>
                #(#docs)*
                pub fn #field(
                    &self,
                ) -> #runtime::logical::#index_reader<'_, #table, #field_name, #tx> {
                    #runtime::logical::#index_reader::new(&self.#member, &self.records)
                }
            });
        }

        quote! {
            impl #runtime::logical::IndexedRecordTable for #table {
                const INDEXES: &'static [#runtime::logical::IndexSpec<Self>] = &[#specs];

                type ReaderInWrite<'write> =
                    #reader<#version, &'write #runtime::logical::WriteTransaction>;
            }

            #schema_ids

            #[doc = #reader_doc]
            #vis struct #reader<
                const VERSION: u64,
                #tx: #runtime::logical::Transaction = #runtime::logical::ReadTransaction,
            > {
                records: #runtime::logical::RecordReader<#table, #tx>,
                #members
            }

            impl<#tx: #runtime::logical::Transaction> #reader<#version, #tx> {
                /// Reads the table in this transaction.
                pub fn new(transaction: &#tx) -> Self {
                    Self {
                        records: #runtime::logical::RecordReader::new(transaction),
                        #values
                    }
                }

                #functions
            }

            impl<#tx: #runtime::logical::Transaction> ::core::ops::Deref for #reader<#version, #tx> {
                type Target = #runtime::logical::RecordReader<#table, #tx>;

                fn deref(&self) -> &Self::Target {
                    &self.records
                }
            }

            impl<'write> #runtime::__private::ReaderInWrite<'write, #table>
                for #reader<#version, &'write #runtime::logical::WriteTransaction>
            {
                fn new(write: &'write #runtime::logical::WriteTransaction) -> Self {
                    Self::new(&write)
                }

                fn tables(
                    &mut self,
                ) -> (
                    &mut #runtime::logical::RecordReader<
                        #table,
                        &'write #runtime::logical::WriteTransaction,
                    >,
                    impl ::core::convert::AsMut<
                        [&mut dyn #runtime::__private::IndexWriter<'write, #table>],
                    >,
                ) {
                    (&mut self.records, [#writers])
                }
            }
        }
    }
}

impl Parse for RecordTable {
    fn parse(input: ParseStream<'_>) -> Result<Self, Error> {
        let docs = input.call(Attribute::parse_outer)?;
        let key = input.parse()?;
        input.parse::<Token![,]>()?;
        let record = input.parse()?;
        input.parse::<Token![,]>()?;
        let vis = input.parse()?;
        let name = input.parse()?;
        input.parse::<Token![,]>()?;
        let version = input.parse()?;
        if !input.is_empty() {
            input.parse::<Token![,]>()?;
        }

        let mut indexes = Vec::<TableIndex>::new();
        if !input.is_empty() {
            let keyword = input.parse::<Ident>()?;
            if keyword != "indexes" {
                return Err(Error::new(keyword.span(), "expected `indexes(..)`"));
            }
            let list;
            syn::parenthesized!(list in input);
            for index in Punctuated::<TableIndex, Token![,]>::parse_terminated(&list)? {
                let field = &index.field;
                if indexes.iter().any(|listed| listed.field == *field) {
                    return Err(Error::new(
                        field.span(),
                        format!("`{field}` already has an index, so remove one of the two"),
                    ));
                }
                indexes.push(index);
            }
            input.parse::<Option<Token![,]>>()?;
        }

        Ok(Self {
            docs,
            key,
            record,
            vis,
            name,
            version,
            indexes,
        })
    }
}

struct TableIndex {
    docs: Vec<Attribute>,
    field: Ident,
    is_unique: bool,
}

impl TableIndex {
    /// The functions that every table has, in a read or in a write.
    const TABLE_FUNCTIONS: [&str; 7] =
        ["get", "insert", "len", "new", "range", "remove", "replace"];
}

impl Parse for TableIndex {
    fn parse(input: ParseStream<'_>) -> Result<Self, Error> {
        let docs = input.call(Attribute::parse_outer)?;
        let kind = input.parse::<Ident>()?;
        let is_unique = kind == "unique";
        if !is_unique && kind != "many" {
            return Err(Error::new(
                kind.span(),
                "write `unique` before the field if no two records may have the same value, or \
                 `many` if they may",
            ));
        }

        let field = input.parse::<Ident>()?;
        let name = field.unraw();
        if Self::TABLE_FUNCTIONS.iter().any(|taken| name == taken) {
            return Err(Error::new(
                field.span(),
                format!(
                    "a field named `{name}` cannot have an index, because the table has its own \
                     `{name}`; rename the field"
                ),
            ));
        }

        Ok(Self {
            docs,
            field,
            is_unique,
        })
    }
}
