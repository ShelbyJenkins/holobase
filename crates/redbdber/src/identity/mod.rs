//! RedbDber - Persistent identity
//! ===============================
//!
//! Names things that outlive the process. A record's table name and version are
//! a caller's to choose, so [`record`] is public. An [`Ident`] is derived from
//! a Rust definition and only ever read back out of an encoding, so it is not.

pub(crate) mod grammar;
#[doc(hidden)]
pub mod ident;
pub mod record;

#[doc(hidden)]
pub use ident::*;
pub use record::*;
