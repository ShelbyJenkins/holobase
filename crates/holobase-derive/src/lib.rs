//! holobase-derive - storage and structural ordering macros
//! =========================================================
//!
//! The macros that `holobase` exports.

mod database;
mod input;
mod payload;
mod record_table;

use input::{Version, reject_borrowed, table_attributes};
use proc_macro::TokenStream;
use proc_macro_crate::{FoundCrate, crate_name};
use proc_macro2::TokenStream as TokenStream2;
use quote::{ToTokens, format_ident, quote, quote_spanned};
use syn::{
    Data, DataEnum, DeriveInput, Error, Fields, Ident, Token, Type, ext::IdentExt,
    parse_macro_input, punctuated::Punctuated, spanned::Spanned,
};

/// Makes a struct or an enum storable. Its fields and variants compare in declaration
/// order. A struct `Human` also gets a `HumanView`, with a function for each field.
///
/// `#[holobase(newtype)]` goes on a struct with one field. The struct is then stored
/// and compared exactly like that field.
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

    payload::expand(&input, args.into())
        .unwrap_or_else(|error| input::item_with_error(&input, error))
        .into()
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

/// Declares a database by its name, version and tables. The name and version are stored in
/// its files, and a file with others is refused.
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
