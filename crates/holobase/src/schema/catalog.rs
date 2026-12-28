//! What a struct or an enum declares about itself, written by `#[holobase]`.
//!
//! [`FieldSchema`] finds a field by its name, and [`FieldsSchema`] lists the
//! fields in order. Enums have [`VariantSchema`] and [`VariantsSchema`]. The
//! lists are read only when compiling, for the schema id and for checks.

use super::render::Schema;
use crate::{
    __private::StoredPart,
    identity::Ident,
    logical::{Orderable, Sealed, Storable},
};

// ------------------------------------------------------------------------- //
// Fields
// ------------------------------------------------------------------------- //

/// One field of the struct `Self`. `Name` is the name of the field as a type, so
/// `<Human as FieldSchema<TS!(email)>>::Value` is the type of the field `email`.
#[diagnostic::on_unimplemented(
    message = "`{Self}` has no field with this name",
    label = "no such field on this record",
    note = "fields are declared by `#[holobase]` on the record; check the spelling"
)]
pub trait FieldSchema<Name: tstr::IsTStr + ?Sized>: Storable {
    /// The field's stored value type.
    type Value: Storable;

    /// Where this field starts in an archived record.
    const ARCHIVED_OFFSET: usize;

    /// Borrows this field out of the record.
    fn project(&self) -> &Self::Value;

    /// Borrows this field out of an archived record.
    fn project_archived(record: &::rkyv::Archived<Self>) -> &::rkyv::Archived<Self::Value>;

    /// Reads this field of a stored record, after checking it and no other.
    fn read(record: &[u8]) -> &::rkyv::Archived<Self::Value> {
        StoredPart::<::rkyv::Archived<Self>>::root(record)
            .part(Self::ARCHIVED_OFFSET)
            .check()
    }
}

/// The type of `Owner`'s field `Name`.
pub type FieldValue<Owner, Name> = <Owner as FieldSchema<Name>>::Value;

/// The name and the schema of a field, as an entry of [`FieldsSchema::FIELDS`].
pub struct FieldDesc {
    name: Ident<'static>,
    value_schema: &'static Schema,
}

impl FieldDesc {
    pub const fn of<Owner, Name>() -> Self
    where
        Owner: FieldSchema<Name>,
        Name: tstr::IsTStr + ?Sized,
        FieldValue<Owner, Name>: Orderable,
    {
        Self {
            name: Ident::from_type_name::<Name>(),
            value_schema: <FieldValue<Owner, Name> as Storable>::SCHEMA,
        }
    }

    pub const fn name(&self) -> &Ident<'static> {
        &self.name
    }

    pub const fn value_schema(&self) -> &'static Schema {
        self.value_schema
    }
}

/// A record's fields in declaration order.
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be used as a table record",
    label = "expected a struct declared with plain `#[holobase]`",
    note = "pass a record struct as the second argument of `record_table!`. Enums and \
            `#[holobase(newtype)]` wrappers can be keys or fields"
)]
pub trait FieldsSchema: Sealed + 'static {
    const FIELDS: &'static [FieldDesc];
}

/// The checks that a record's list of fields has to pass.
impl FieldDesc {
    /// Rejects a record that declares one name twice, because its schema id would be
    /// ambiguous.
    pub const fn assert_unique_names<Owner: FieldsSchema + ?Sized>() {
        let fields = Owner::FIELDS;

        let mut left = 0;
        while left < fields.len() {
            let mut right = left + 1;
            while right < fields.len() {
                if fields[left].name.const_eq(&fields[right].name) {
                    ::const_panic::concat_panic!(
                        "\nrecord declares the same field name twice",
                        "\nname: ",
                        fields[left].name.encode(),
                    );
                }
                right += 1;
            }
            left += 1;
        }
    }

    pub const fn assert_catalog<Owner: FieldsSchema + ?Sized, const FIELD_COUNT: usize>() {
        Self::assert_unique_names::<Owner>();

        let fields = Owner::FIELDS;
        ::const_panic::concat_assert!(
            fields.len() == FIELD_COUNT,
            "\nrecord field count does not match its declaration",
            "\nexpected: ",
            FIELD_COUNT,
            "\nactual: ",
            fields.len(),
        );
    }

    /// Checks that the field at `POSITION` has this name.
    pub const fn assert_at<Owner, Name, const POSITION: usize>()
    where
        Owner: FieldsSchema + FieldSchema<Name> + ?Sized,
        Name: tstr::IsTStr + ?Sized,
    {
        let fields = Owner::FIELDS;
        ::const_panic::concat_assert!(
            POSITION < fields.len(),
            "\nrecord field position is outside its descriptor list",
            "\nfield: ",
            Name::STR,
            "\nposition: ",
            POSITION,
            "\nfield count: ",
            fields.len(),
        );

        let field = &fields[POSITION];
        let expected_name = Ident::from_type_name::<Name>();
        ::const_panic::concat_assert!(
            field.name.const_eq(&expected_name),
            "\nrecord field position does not match its declaration",
            "\nposition: ",
            POSITION,
            "\nexpected field: ",
            expected_name.encode(),
            "\nactual field: ",
            field.name.encode(),
        );
    }
}

// ------------------------------------------------------------------------- //
// Variants
// ------------------------------------------------------------------------- //

/// One variant of the enum `Self`, like [`FieldSchema`] for a field.
#[diagnostic::on_unimplemented(
    message = "`{Self}` has no variant with this name",
    label = "no such variant on this enum"
)]
pub trait VariantSchema<Name: tstr::IsTStr + ?Sized>: Sealed {
    /// The values of the variant as a tuple, or `()` if it has none.
    type Payload: Storable + ?Sized;
}

/// The name and the schema of a variant, as an entry of [`VariantsSchema::VARIANTS`].
pub struct VariantDesc {
    name: Ident<'static>,
    payload_schema: &'static Schema,
}

impl VariantDesc {
    pub const fn of<Owner, Name>() -> Self
    where
        Owner: VariantSchema<Name>,
        Name: tstr::IsTStr + ?Sized,
    {
        Self {
            name: Ident::from_type_name::<Name>(),
            payload_schema: <<Owner as VariantSchema<Name>>::Payload as Storable>::SCHEMA,
        }
    }

    pub const fn name(&self) -> &Ident<'static> {
        &self.name
    }

    pub const fn payload_schema(&self) -> &'static Schema {
        self.payload_schema
    }
}

/// An enum's variants in declaration order.
pub trait VariantsSchema: Sealed + 'static {
    const VARIANTS: &'static [VariantDesc];
}
