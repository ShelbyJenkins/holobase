//! holobase-derive - databases
//! ===========================
//!
//! `database!` writes out a database and its read and write transactions, which
//! have a field for each table.

use super::*;
use proc_macro2::Span;
use syn::{
    Attribute, Visibility,
    parse::{Parse, ParseStream},
};

pub struct Database {
    docs: Vec<Attribute>,
    vis: Visibility,
    name: Ident,
    version: Version,
    tables: Punctuated<DatabaseTable, Token![,]>,
}

impl Database {
    /// The functions that open a database and what they do.
    const OPENERS: [(&str, &str); 4] = [
        (
            "create_new",
            "Creates the database in a new file.\n\n\
             Failed initialization can leave a file behind. A retry then returns `FileExists`. \
             Use `open_or_create` to finish an interrupted creation once locking is available.",
        ),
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
            version: Version(version),
            tables,
        } = self;
        let runtime = resolve_runtime_path()?;
        let stored_name = name.unraw().to_string();
        let logical = quote!(#runtime::logical);
        let private = quote!(#runtime::__private);
        let read = format_ident!("{name}Read");
        let read_tables = format_ident!("__Holobase{}ReadTables", name);
        let read_doc = format!(
            "`{name}` in a read transaction, with a field for each table, as in [`{stored_name}Write`]."
        );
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
        for entry in tables {
            let DatabaseTable { docs, field, table } = entry;
            // The compiler's errors point to the table.
            let span = Span::call_site().located_at(table.span());
            // Resolve accessors through the declaration so a wrong version fails only in TABLES.
            let record_table = quote_spanned!(span=>
                <<#table as #private::TableReference>::Declared as #private::RecordTable>
            );

            let checked = entry.checked_table();
            specs.extend(quote_spanned!(span=> <#checked as #private::RecordTable>::TABLE_SPEC,));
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
                const TABLES: &'static [#private::TableSpec; #table_count] = &[#specs];

                /// Returns a reusable builder with redb's default cache size.
                pub fn builder() -> #logical::DatabaseBuilder<Self> {
                    #private::Database::builder(Self::ID, Self::TABLES, |database| {
                        Self(#private::PrivateField::new(database))
                    })
                }

                #(#openers)*

                /// Opens an existing database read-only and returns the snapshot used to
                /// validate its schema. All declared tables and indexes must already exist.
                ///
                /// Shared writers can keep committing. Exclusive writer opens fail
                /// while the snapshot is held. Call again to see later commits.
                /// Opening can wait for a shared writer to finish opening, with no timeout.
                ///
                /// Requires a local filesystem with byte-range locks. This never creates,
                /// repairs or reconciles the database.
                pub fn read_existing(
                    path: impl ::core::convert::AsRef<::std::path::Path>,
                ) -> ::core::result::Result<#read, #logical::SharedOpenErr> {
                    let transaction = #private::ReadTransaction::read_existing(
                        &Self::builder(), path.as_ref(),
                    )?;
                    ::core::result::Result::Ok(#read(#private::ReadSnapshot::new(transaction)))
                }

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

                    ::core::result::Result::Ok(#read(#private::ReadSnapshot::new(transaction)))
                }

                /// Commits the changes if `change` succeeds and drops them if it fails.
                /// Waits for any active writer to finish. Use [`Self::try_write`] to
                /// skip the change when the writer is busy.
                ///
                /// Use the supplied transaction inside `change`. Calling `write`,
                /// `open_shared_existing` or `open_shared_or_create` for the same file
                /// can deadlock, even if you use another handle.
                pub fn write<R, E: ::core::convert::From<#logical::TableErr>>(
                    &self,
                    change: impl ::core::ops::FnOnce(
                        &mut #write<'_>,
                    ) -> ::core::result::Result<R, E>,
                ) -> ::core::result::Result<R, E> {
                    let transaction = #private::PrivateField::get(&self.0)
                        .write().map_err(#logical::TableErr::Database)?;
                    transaction.run(|transaction| change(&mut Self::new_write(transaction)))
                }

                /// Tries to start a write without waiting for another writer to finish.
                /// Returns `Ok(None)` on contention without calling `change`.
                ///
                /// Once acquired, runs `change` exactly once as in [`Self::write`] and
                /// returns `Ok(Some(result))` after commit. A closure error rolls back
                /// the changes. All errors, including acquisition and commit failures,
                /// propagate as `Err`.
                ///
                /// Internal synchronization, disk I/O, user code and commit can still
                /// block. A peer suspended while it holds one of redb's short internal
                /// locks can stall this call indefinitely, before or after the writer
                /// lock is acquired. See the builder's `open_shared_existing` for what
                /// else it stalls.
                pub fn try_write<R, E: ::core::convert::From<#logical::TableErr>>(
                    &self,
                    change: impl ::core::ops::FnOnce(
                        &mut #write<'_>,
                    ) -> ::core::result::Result<R, E>,
                ) -> ::core::result::Result<::core::option::Option<R>, E> {
                    #private::PrivateField::get(&self.0)
                        .try_write().map_err(#logical::TableErr::Database)?
                        .map(|transaction| {
                            transaction.run(|transaction| change(&mut Self::new_write(transaction)))
                        })
                        .transpose()
                }

                /// Closes the database and returns the errors that dropping it ignores.
                /// Dropping it still closes it.
                ///
                /// A snapshot from [`Self::read`] keeps the database open and stays
                /// usable. While one is alive, nothing is closed and the database comes
                /// back in `CloseErr::SnapshotsOpen`, to close again once they are dropped.
                ///
                /// After `Ok`, this handle's file and locks are released and every
                /// commit is stored. A shared handle skips redb's shutdown work while a
                /// peer writes, so the next open can still need recovery if the peers
                /// do not close cleanly either.
                ///
                /// Waits for the disk. A peer suspended while it holds one of redb's
                /// short internal locks can stall this call indefinitely.
                pub fn close(self) -> ::core::result::Result<(), #logical::CloseErr<Self>> {
                    #private::PrivateField::into_inner(self.0)
                        .close(|database| Self(#private::PrivateField::new(database)))
                }
            }

            #[doc = #read_doc]
            #vis struct #read(#private::ReadSnapshot<<Self as ::core::ops::Deref>::Target>);

            // Keep the field list out of the caller's namespace. Only lend the readers
            // so a table from another snapshot cannot be swapped in.
            const _: () = {
                #vis struct #read_tables {
                    #readers
                }

                impl ::core::convert::From<#private::ReadTransaction> for #read_tables {
                    fn from(transaction: #private::ReadTransaction) -> Self {
                        Self { #reader_values }
                    }
                }

                impl ::core::ops::Deref for #read {
                    type Target = #read_tables;

                    fn deref(&self) -> &Self::Target {
                        self.0.tables()
                    }
                }
            };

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
        let tables = Punctuated::<DatabaseTable, Token![,]>::parse_terminated(&list)?;
        let mut fields = std::collections::HashSet::new();
        for table in &tables {
            let field = table.field.unraw();
            if !fields.insert(field.clone()) {
                return Err(Error::new(
                    field.span(),
                    format!("database field `{field}` is already declared"),
                ));
            }
        }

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

impl DatabaseTable {
    // Check the version once in TABLES. A type alias can take a wider integer,
    // so let Rust infer the parameter type before checking for truncation.
    fn checked_table(&self) -> Type {
        let mut table = self.table.clone();
        loop {
            table = match table {
                Type::Group(group) => *group.elem,
                Type::Paren(paren) => *paren.elem,
                _ => break,
            };
        }
        if let Type::Path(path) = &mut table
            && let Some(segment) = path.path.segments.last_mut()
            && let syn::PathArguments::AngleBracketed(args) = &mut segment.arguments
            && args.args.len() == 1
            && let syn::GenericArgument::Const(arg) = &mut args.args[0]
        {
            let mut tokens = arg.to_token_stream();
            while let Ok(group) = syn::parse2::<proc_macro2::Group>(tokens.clone()) {
                tokens = group.stream();
            }
            if let Ok(literal) = syn::parse2::<syn::LitInt>(tokens)
                && let Ok(value) = literal.base10_parse::<u128>()
                && value > u128::from(u64::MAX)
            {
                let span = Span::call_site().located_at(literal.span());
                let widened = quote!(__holobase_version as ::core::primitive::u128);
                *arg = syn::Expr::Verbatim(quote_spanned! {span=> {
                    let __holobase_version = #literal;
                    ::core::assert!(
                        __holobase_version > 0 && #widened == #value,
                        "table version overflow"
                    );
                    __holobase_version
                }});
            }
        }
        table
    }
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
