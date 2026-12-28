//! Holobase - Declaration seal
//! ============================
//!
//! Keeps other crates from implementing this crate's traits by hand. Such an
//! implementation could compile and still not match the data that is already
//! stored.
//!
//! This only catches accidents. Macros expand in the caller's crate, so
//! everything they name, [`Sealed`] too, can also be named there by hand. The
//! const checks in [`schema`](crate::schema) and
//! [`Ident`](crate::identity::Ident) apply to every implementation.

/// Implemented only by this crate and by the code that its macros write.
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "`{Self}` was not declared by a holobase macro",
    label = "this type implements a contract it was not given",
    note = "storage contracts are derived, not written: put `#[holobase]` on a \
            record or declare a table with `record_table!`"
)]
pub trait Sealed {}

/// A field of a generated type. The caller's module can reach that type's private
/// fields, so the value is private here instead. `Owner` is that type, which keeps the
/// value from being moved into another one.
pub struct PrivateField<Owner, Value>(Value, core::marker::PhantomData<fn() -> Owner>);

impl<Owner, Value> PrivateField<Owner, Value> {
    pub fn new(value: Value) -> Self {
        Self(value, core::marker::PhantomData)
    }

    pub fn get(field: &Self) -> &Value {
        &field.0
    }

    pub fn get_mut(field: &mut Self) -> &mut Value {
        &mut field.0
    }

    pub fn into_inner(field: Self) -> Value {
        field.0
    }
}
