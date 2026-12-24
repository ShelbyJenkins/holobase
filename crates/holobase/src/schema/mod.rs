//! Holobase - Schema identity
//! ===========================
//!
//! A stored type carries a fixed [`Schema`] graph. Generic schemas compose by
//! referring to child graphs, so their Rust representation never depends on
//! the rendered length. [`schema_id!`](crate::schema_id) measures and renders
//! that graph into an exact static string where the complete type is concrete.

mod catalog;
pub(crate) mod grammar;
mod render;

pub use render::Schema;

/// Implementation support for `#[holobase]`.
///
/// Everything a macro expansion has to name, and nothing a caller does. Naming
/// one of these paths by hand still does not get an implementation through:
/// every trait here is [sealed](crate::logical::sealed::Sealed).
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
pub(crate) use catalog::{
    FieldDesc, FieldSchema, FieldValue, FieldsSchema, VariantDesc, VariantSchema, VariantsSchema,
};
