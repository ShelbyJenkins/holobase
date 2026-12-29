//! A typed database layer over [redb](https://www.redb.org). Records and keys are ordinary Rust
//! structs and enums. Tables, indexes, and the database are declared with macros and checked when
//! compiling. See the [website](https://shelbyjenkins.github.io/holobase/) for more.
//!
//! ```no_run
//! use holobase::{database, holobase, record_table};
//!
//! #[holobase]
//! pub struct Human {
//!     created: u64,
//!     email: String,
//! }
//!
//! // The key, the record, the table and its version, and its indexes.
//! record_table!(u64, Human, pub Humans, 1, indexes(unique email, many created));
//!
//! database! {
//!     pub AppDatabase<1> {
//!         humans: Humans<1>,
//!     }
//! }
//!
//! fn main() -> Result<(), Box<dyn std::error::Error>> {
//!     let database = AppDatabase::open_or_create("app.redb")?;
//!
//!     let human = Human {
//!         created: 10,
//!         email: "human@example.com".to_owned(),
//!     };
//!     database.write(|tx| tx.humans.insert(&1, &human))?;
//!
//!     let read = database.read()?;
//!     if let Some((key, human)) = read.humans.email().get("human@example.com")? {
//!         // The record is not decoded. Only this field is read.
//!         println!("{} was created at {}", key.view(), human.view().created());
//!     }
//!
//!     Ok(())
//! }
//! ```

// Let macro-emitted `::holobase::...` paths resolve inside this crate too
// (e.g. in tests), not only in downstream crates.
extern crate self as holobase;

pub use holobase_derive::{database, holobase, record_table};

pub mod identity;
pub mod logical;
pub mod schema;

/// Implementation details named by macros in downstream crates.
#[doc(hidden)]
pub mod __private {
    pub use crate::logical::__private::*;
    pub use rkyv;
    pub use tstr;
}

use core::marker::PhantomData;
use identity::*;
use schema::*;

enum RecordKind {}

impl RecordKind {
    const UNINDEXED_SET: &'static str = "unindexed_set";
    const INDEXED_SET: &'static str = "indexed_set";
}

#[derive(Debug, PartialEq, Eq)]
enum MapKind {
    Set,
    Map,
}

impl MapKind {
    const SET: &'static str = "set";
    const MAP: &'static str = "map";
}
