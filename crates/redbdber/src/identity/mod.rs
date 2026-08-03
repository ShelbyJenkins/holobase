//! RedbDber - Persistent identity
//! ===============================
//!
//! Names things that outlive the process. A record's table name and version are
//! a caller's to choose, so [`record`] is public. An [`Ident`] is derived from
//! a Rust definition and only ever read back out of an encoding, so it is not.
//!
//! What those names are composed *into* is [`schema`](crate::schema)'s job.
//! This module owns only the pieces and the rules each one answers to.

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
