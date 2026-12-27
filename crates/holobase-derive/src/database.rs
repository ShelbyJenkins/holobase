//! holobase-derive - databases
//! ===========================
//!
//! `database!` writes out a database and its read and write transactions, which
//! have a field for each table.

use super::*;
use proc_macro2::Span;
use syn::{
    Attribute, LitInt, Visibility,
    parse::{Parse, ParseStream},
};

pub struct Database {
    docs: Vec<Attribute>,
    vis: Visibility,
    name: Ident,
    version: LitInt,
    tables: Punctuated<DatabaseTable, Token![,]>,
}

impl Database {
    /// The functions that open a database and what they do.
    const OPENERS: [(&str, &str); 4] = [
        ("create_new", "Creates the database in a new file."),
        ("open_existing", "Opens the database in an existing file."),
        (
            "open_or_create",
            "Opens the database in a file, or creates it if the file is missing.",
        ),
        (
            "reconcile",
            "Opens the database in an existing file, and changes its indexes to the declared ones \
             if they differ.",
        ),
    ];

    pub fn expand(&self) -> Result<TokenStream2, Error> {
        let Self {
            docs,
            vis,
            name,
            version,
            tables,
        } = self;
        let runtime = resolve_runtime_path()?;
        let stored_name = name.unraw().to_string();
        let logical = quote!(#runtime::logical);
        let private = quote!(#runtime::__private);
        let read = format_ident!("{name}Read");
        let read_doc = format!("`{name}` in a read transaction, with a field for each table.");
        let write = format_ident!("{name}Write");
        let write_doc = format!("`{name}` in a write transaction, with a field for each table.");

        let openers = Self::OPENERS.map(|(function, doc)| {
            let function = Ident::new(function, Span::call_site());
            quote! {
                #[doc = #doc]
                pub fn #function(
                    path: impl ::core::convert::AsRef<::std::path::Path>,
                ) -> ::core::result::Result<Self, #logical::DatabaseErr> {
                    Self::builder().#function(path)
                }
            }
        });

        // With a fixed length, a table that is missing in the list is a compile error.
        let table_count = tables.len();
        let mut specs = TokenStream2::new();
        let mut readers = TokenStream2::new();
        let mut reader_values = TokenStream2::new();
        let mut writers = TokenStream2::new();
        let mut writer_values = TokenStream2::new();
        for DatabaseTable { docs, field, table } in tables {
            // The compiler's errors point to the table.
            let span = Span::call_site().located_at(table.span());
            let record_table = quote_spanned!(span=> <#table as #private::RecordTable>);

            specs.extend(quote_spanned!(span=> <#table>::SPEC,));
            readers.extend(quote_spanned!(span=> #(#docs)* pub #field: #record_table::Reader,));
            reader_values.extend(quote_spanned! {span=>
                #field: <#record_table::Reader>::new(&transaction),
            });
            writers.extend(quote_spanned! {span=>
                #(#docs)* pub #field: #record_table::Writer<'write>,
            });
            writer_values.extend(quote_spanned! {span=>
                #field: <#record_table::Writer<'write>>::new(transaction),
            });
        }

        Ok(quote! {
            #(#docs)*
            #vis struct #name(#private::PrivateField<Self, #private::Database>);

            impl #name {
                const ID: #private::DatabaseId = #private::DatabaseId::new(#stored_name, #version);
                const TABLES: &'static [#private::TableSpec; #table_count] = {
                    use #private::{IndexedRecordTable as _, UnindexedRecordTable as _};

                    &[#specs]
                };

                /// Returns a reusable builder with redb's default cache size.
                pub fn builder() -> #logical::DatabaseBuilder<Self> {
                    #private::Database::builder(Self::ID, Self::TABLES, |database| {
                        Self(#private::PrivateField::new(database))
                    })
                }

                #(#openers)*

                /// Checks the file for damage and verifies the declared indexes against
                /// their records. Opening a file skips this scan.
                pub fn check_integrity(
                    path: impl ::core::convert::AsRef<::std::path::Path>,
                ) -> ::core::result::Result<(), #logical::DatabaseErr> {
                    Self::builder().check_integrity(path)
                }

                /// Starts a read transaction. It sees the database as it is now, whatever is
                /// written later, and keeps the file open until it is dropped.
                pub fn read(&self) -> ::core::result::Result<#read, #logical::DatabaseErr> {
                    let transaction = #private::PrivateField::get(&self.0).read()?;

                    ::core::result::Result::Ok(#read { #reader_values })
                }

                /// Commits the changes if `change` succeeds and drops them if it fails.
                ///
                /// Only one write runs at a time, so a second one started inside `change`
                /// would wait forever.
                pub fn write<R, E: ::core::convert::From<#logical::TableErr>>(
                    &self,
                    change: impl ::core::ops::FnOnce(
                        &mut #write<'_>,
                    ) -> ::core::result::Result<R, E>,
                ) -> ::core::result::Result<R, E> {
                    let transaction = #private::PrivateField::get(&self.0)
                        .write().map_err(#logical::TableErr::Database)?;
                    let result = change(&mut Self::new_write(&transaction))?;
                    transaction.commit().map_err(#logical::TableErr::Database)?;

                    ::core::result::Result::Ok(result)
                }
            }

            #[doc = #read_doc]
            #vis struct #read {
                #readers
            }

            #[doc = #write_doc]
            #vis struct #write<'write> {
                #writers
            }

            // Not a part of `write`, whose `R` and `E` would hide tables with these names.
            impl #name {
                fn new_write<'write>(
                    transaction: &'write #private::WriteTransaction,
                ) -> #write<'write> {
                    #write { #writer_values }
                }
            }

            // Check the declaration even if the database is never opened.
            const _: #private::DatabaseId = #name::ID;
            const _: () = #private::TableSpec::assert_distinct(#name::TABLES);
        })
    }
}

impl Parse for Database {
    fn parse(input: ParseStream<'_>) -> Result<Self, Error> {
        let docs = table_attributes(input)?;
        let vis = input.parse()?;
        let name = input.parse()?;
        input.parse::<Token![<]>()?;
        let version = input.parse()?;
        input.parse::<Token![>]>()?;
        let list;
        syn::braced!(list in input);
        if list.is_empty() {
            return Err(list.error("expected a table, such as `humans: Humans<1>`"));
        }
        let tables = Punctuated::parse_terminated(&list)?;

        Ok(Self {
            docs,
            vis,
            name,
            version,
            tables,
        })
    }
}

struct DatabaseTable {
    docs: Vec<Attribute>,
    field: Ident,
    table: Type,
}

impl Parse for DatabaseTable {
    fn parse(input: ParseStream<'_>) -> Result<Self, Error> {
        let docs = table_attributes(input)?;
        let field = input.parse()?;
        input.parse::<Token![:]>()?;
        let table = input.parse()?;

        Ok(Self { docs, field, table })
    }
}
