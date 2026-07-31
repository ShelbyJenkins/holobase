//! RedbDber - Declaration seal
//! ============================
//!
//! Reserves the schema-declaration traits for `#[redbdber]` and this crate's
//! own [`native`](super::native) floor.
//!
//! A schema declaration is not ordinary API surface. It names persistent
//! fields, fixes their comparison order, and pins the id a stored column is
//! validated against, so a hand-written one can produce a record that compiles
//! and then disagrees with what is already in the database. The attribute
//! derives all of it from the Rust definition, which is the only source that
//! cannot drift from the type it describes.
//!
//! # What the seal does not do
//!
//! It is a signpost, not a wall. A derive macro expands in the caller's crate,
//! so every path it names has to be reachable from there, including this one.
//! Anyone willing to write `impl ::redbdber::__private::Sealed for MyType {}`
//! is past it. That is a limit of derive-based sealing in general and not
//! something this crate can close.
//!
//! So the seal states the intent and catches the accident. The const checks in
//! [`fields`](super::fields), [`schema`](super::schema), and
//! [`Ident`](crate::identity::Ident) remain the enforcement, because they hold
//! whether or not a declaration came from the attribute.

/// Restricts who may declare a schema.
///
/// `#[redbdber]` emits one impl per type it expands on, and
/// [`native`](super::native) implements it for the foreign types this crate
/// audits itself. Nothing else is expected to.
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "`{Self}` was not declared by a redbdber macro",
    label = "this type implements a contract it was not given",
    note = "storage contracts are derived, not written: put `#[redbdber]` on a \
            record or declare a table with `record_table!`"
)]
pub trait Sealed {}
