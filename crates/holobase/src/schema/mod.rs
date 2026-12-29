//! Holobase - Schema identity
//! ===========================
//!
//! Every stored type has a [`Schema`], which describes its structure. Rendered
//! as text, it is the type's schema id, which redb stores with a table and
//! compares when the table is opened.
//!
//! A generic type such as `Vec<T>` cannot render its own id, because Rust
//! cannot compute the length of the text from `T`.
//! [`schema_id!`](crate::schema_id) renders it where the whole type is known.

mod catalog;
pub(crate) mod grammar;
mod render;

pub use render::Schema;

/// What the code written by the macros has to name. Not meant for callers.
#[doc(hidden)]
pub mod __private {
    pub use super::catalog::{
        FieldDesc, FieldSchema, FieldValue, FieldsSchema, VariantDesc, VariantSchema,
        VariantsSchema,
    };
    pub use super::render::{Schema, finish};
}

// Visible to this crate's own modules, which reach each other through
// `use super::*`. Not a public path.
pub(crate) use catalog::{FieldDesc, FieldSchema, FieldValue, FieldsSchema};
