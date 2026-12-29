//! Holobase - Persistent identity
//! ===============================
//!
//! The names and versions that are stored in a database file, and the rules for
//! each.

#[doc(hidden)]
pub mod ident;
pub mod record;
#[doc(hidden)]
pub mod schema;

#[doc(hidden)]
pub use ident::*;
pub use record::*;
#[doc(hidden)]
pub use schema::*;
