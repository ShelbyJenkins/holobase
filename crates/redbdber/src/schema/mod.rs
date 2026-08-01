//! RedbDber - Schema identity
//! ===========================
//!
//! Renders a stored type's persistent schema id, at compile time. The id is
//! what redb validates when it opens a column, so it is the thing that decides
//! whether bytes already on disk may be read back as this type.
//!
//! The surface is one item wide: a stored type carries
//! [`Storable::SCHEMA_ID`](crate::logical::Storable::SCHEMA_ID), and one of the
//! per-shape macros — [`fields_schema_id!`](crate::fields_schema_id),
//! [`variants_schema_id!`](crate::variants_schema_id),
//! [`newtype_schema_id!`](crate::newtype_schema_id) — is how a concrete one
//! builds it. Everything below — the reserved alphabet, the shape builders, the
//! field and variant declarations — is reachable only through
//! [`__private`](self::__private), which exists so `#[redbdber]` can expand into
//! it and for no other reason.
//!
//! The one piece of this worth carrying around is why there are two ways to
//! build an id rather than one. An array's length is part of its type, so a
//! length computed from a generic parameter is not a length the compiler can
//! name. A concrete shape measures its members and writes straight into an
//! array of exactly that size: nothing copied twice, no maximum. A generic
//! container has nowhere to put the bytes but [`Encoded`], a buffer of one
//! fixed width, and [`SCHEMA_ID_CAPACITY`] bounds it and only it.
//! [`const_schema_id`](crate::const_schema_id) is that constraint written out
//! as code, including the version that does not compile.

mod catalog;
pub(crate) mod grammar;
mod render;

pub use render::{Encoded, SCHEMA_ID_CAPACITY};

/// Implementation support for `#[redbdber]`.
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
    pub use super::render::{
        array, boxed, fields_into, fields_len, finish, leaf, newtype_into, newtype_len, optional,
        sequence, tuple, variants, variants_into, variants_len,
    };
}

// Visible to this crate's own modules, which reach each other through
// `use super::*`. Not a public path.
pub(crate) use catalog::{
    FieldDesc, FieldSchema, FieldValue, FieldsSchema, VariantDesc, VariantSchema, VariantsSchema,
};
// The exact-path builders are absent on purpose: the per-shape macros name
// them through `__private`, and nothing else should reach for half of a
// measure/render pair.
pub(crate) use render::{array, boxed, leaf, optional, sequence, tuple, variants};
