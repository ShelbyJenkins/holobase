//! What a record or enum declares about itself.
//!
//! A field is declared by one [`FieldSchema`] implementation keyed by the
//! field's type-level name, and a record's order is one [`FieldsSchema::FIELDS`]
//! slice of [`FieldDesc`]. Enums mirror this with [`VariantSchema`] and
//! [`VariantsSchema`].
//!
//! Splitting the two is what keeps this small. Declaration answers "what is the
//! field named `email`", which is a lookup and wants to be keyed by name.
//! Ordering answers "which field comes first", which is a list and wants to be
//! a list. Neither job needs the other's shape, and neither needs a type-level
//! linked list to walk.
//!
//! [`render`](super::render) reads these lists to build an id. Comparison never
//! reads them: `#[holotype]` knows the order at expansion time and emits a
//! straight-line comparator, so the comparison path stays fully monomorphized.
//! The list records that the order exists so it lands in the persistent id; it
//! does not implement it.

use super::render::Schema;
use crate::{identity::Ident, logical::Orderable, logical::Sealed, logical::Storable};

// ------------------------------------------------------------------------- //
// Fields
// ------------------------------------------------------------------------- //

/// One declared field of `Self`, keyed by its persistent name.
///
/// The implementation is the only declaration of the field: it names the value
/// type and how to borrow it. Everything else about the field is derived. The
/// name is a type parameter rather than an associated type because a name is
/// how callers address a field, so keying on it makes lookup ordinary trait
/// resolution — `<Human as FieldSchema<TS!(email)>>::Value` — with no search
/// through a chain and no inference-driven path parameter.
///
/// `Self` is the record, so the implementation always has a local type to hang
/// off. That is not incidental: a marker struct owned by this crate could not
/// be the implementing type in a downstream crate.
#[diagnostic::on_unimplemented(
    message = "`{Self}` has no field with this name",
    label = "no such field on this record",
    note = "fields are declared by `#[holotype]` on the record; check the spelling"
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
}

/// The value type of `Owner`'s field named `Name`.
///
/// A field's value type is a lookup result rather than something a caller
/// restates, so it cannot drift from the declaration.
pub type FieldValue<Owner, Name> = <Owner as FieldSchema<Name>>::Value;

/// One field in its declared position, with its owner and value type erased.
///
/// Erasure is what makes the order a plain slice. The value type survives as
/// `value_schema`, which can only have come from the declared
/// [`FieldSchema::Value`], so an entry cannot claim a schema its field does not
/// have.
pub struct FieldDesc {
    name: Ident<'static>,
    compared: bool,
    value_schema: &'static Schema,
}

impl FieldDesc {
    /// Declares that comparison reads this field.
    ///
    /// The field's value type must be [`Orderable`]. A compared field whose type
    /// compares `Equal` for everything would silently contribute nothing to the
    /// record's order while still making the record look ordered.
    pub const fn compared<Owner, Name>() -> Self
    where
        Owner: FieldSchema<Name>,
        Name: tstr::IsTStr + ?Sized,
        FieldValue<Owner, Name>: Orderable,
    {
        Self {
            name: Ident::from_type_name::<Name>(),
            compared: true,
            value_schema: <FieldValue<Owner, Name> as Storable>::SCHEMA,
        }
    }

    /// Declares that comparison skips this field.
    pub const fn payload<Owner, Name>() -> Self
    where
        Owner: FieldSchema<Name>,
        Name: tstr::IsTStr + ?Sized,
    {
        Self {
            name: Ident::from_type_name::<Name>(),
            compared: false,
            value_schema: <FieldValue<Owner, Name> as Storable>::SCHEMA,
        }
    }

    /// Returns the persistent field name.
    pub const fn name(&self) -> &Ident<'static> {
        &self.name
    }

    /// Returns whether comparison reads this field.
    pub const fn is_compared(&self) -> bool {
        self.compared
    }

    /// Returns this field's value schema.
    pub const fn value_schema(&self) -> &'static Schema {
        self.value_schema
    }
}

/// A record's fields, in comparison order.
///
/// The slice is the sole ordering. Reordering comparison is reordering these
/// lines, and whether comparison reads a field is stated here rather than on
/// the field, because it is a property of the record's order and not of the
/// field itself.
pub trait FieldsSchema: Sealed + 'static {
    const FIELDS: &'static [FieldDesc];
}

/// The checks a record's descriptor list has to pass.
///
/// These read `Owner::FIELDS`, which is a list of these, so they belong to the
/// descriptor rather than to a free function beside it. An inherent impl also
/// keeps them `const`, which a trait cannot, and keeps them out of reach of the
/// records they check: a record supplies the list and this crate supplies the
/// judgement of it.
impl FieldDesc {
    /// Rejects a record that declares one name twice.
    ///
    /// A duplicate would render an ambiguous id and give two fields the same
    /// index target. Two distinct Rust names can normalize to one persistent
    /// [`Ident`], so this is not something the macro emitting `FIELDS` can rule
    /// out by construction.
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

    /// Rejects an [`Orderable`] record that compares nothing.
    ///
    /// A record with no compared field returns `Equal` for every pair of stored
    /// values, which redb reads as one key. Nothing here rejects the record
    /// itself, only its claim to an order: as an ordinary table's value it is
    /// never compared and remains legal.
    pub const fn assert_any_compared<Owner: FieldsSchema + ?Sized>() {
        let fields = Owner::FIELDS;

        let mut position = 0;
        while position < fields.len() {
            if fields[position].compared {
                return;
            }
            position += 1;
        }

        ::const_panic::concat_panic!(
            "\nrecord claims an order but declares no compared field",
            "\nfield count: ",
            fields.len(),
        );
    }

    /// Checks a complete field catalog against the record it was emitted from.
    ///
    /// The counts are what [`assert_at`](Self::assert_at) cannot see. That one
    /// binds a comparator step to the descriptor at its position, so together
    /// the steps pin every position they mention — but a compared field the
    /// comparator never mentions has no step to be pinned by, and would drop
    /// out of the record's order while the descriptor list still claimed it.
    /// Stating both totals is what closes that gap.
    pub const fn assert_catalog<
        Owner: FieldsSchema + ?Sized,
        const FIELD_COUNT: usize,
        const COMPARED_COUNT: usize,
    >() {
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

        let mut compared = 0;
        let mut position = 0;
        while position < fields.len() {
            if fields[position].compared {
                compared += 1;
            }
            position += 1;
        }

        ::const_panic::concat_assert!(
            compared == COMPARED_COUNT,
            "\nrecord compared field count does not match its declaration",
            "\nexpected: ",
            COMPARED_COUNT,
            "\nactual: ",
            compared,
        );
    }

    /// Checks one descriptor's persistent name, position, and compared role.
    pub const fn assert_at<Owner, Name, const POSITION: usize, const COMPARED: bool>()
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

        let expected_role = if COMPARED { "compared" } else { "payload" };
        let actual_role = if field.compared {
            "compared"
        } else {
            "payload"
        };
        ::const_panic::concat_assert!(
            field.compared == COMPARED,
            "\nrecord field comparison role does not match its declaration",
            "\nfield: ",
            expected_name.encode(),
            "\nposition: ",
            POSITION,
            "\nexpected role: ",
            expected_role,
            "\nactual role: ",
            actual_role,
        );
    }
}

// ------------------------------------------------------------------------- //
// Variants
// ------------------------------------------------------------------------- //

/// One declared variant of an enum, keyed by its persistent name.
///
/// The mirror of [`FieldSchema`] for enums: the implementation is the only
/// declaration of the variant's payload, so a variant list can name a variant
/// but cannot invent its shape. A unit variant declares `Payload = ()`.
#[diagnostic::on_unimplemented(
    message = "`{Self}` has no variant with this name",
    label = "no such variant on this enum"
)]
pub trait VariantSchema<Name: tstr::IsTStr + ?Sized>: Sealed {
    /// The variant's stored payload.
    type Payload: Storable + ?Sized;
}

/// One variant in its declared position, with its owner and payload erased.
pub struct VariantDesc {
    name: Ident<'static>,
    payload_schema: &'static Schema,
}

impl VariantDesc {
    /// Describes the variant named `Name`, taking its payload from the owner's
    /// [`VariantSchema`] implementation.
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

    /// Returns the persistent variant name.
    pub const fn name(&self) -> &Ident<'static> {
        &self.name
    }

    /// Returns this variant's payload schema.
    pub const fn payload_schema(&self) -> &'static Schema {
        self.payload_schema
    }
}

/// An enum's variants, in declared order.
///
/// The counterpart of [`FieldsSchema`]: variant declaration order is the
/// comparison order of the discriminants and is recorded in the persistent id.
pub trait VariantsSchema: Sealed + 'static {
    const VARIANTS: &'static [VariantDesc];
}

/// The check an enum's variant list has to pass.
///
/// Inherent for the same reason [`FieldDesc`]'s checks are: it reads a list of
/// these, it stays `const`, and the enum being checked cannot supply it.
impl VariantDesc {
    /// Rejects an enum that declares one variant name twice.
    ///
    /// A duplicate would render an ambiguous id and give two variants the same
    /// discriminant position.
    pub const fn assert_unique_names<Owner: VariantsSchema + ?Sized>() {
        let variants = Owner::VARIANTS;

        let mut left = 0;
        while left < variants.len() {
            let mut right = left + 1;
            while right < variants.len() {
                if variants[left].name.const_eq(&variants[right].name) {
                    ::const_panic::concat_panic!(
                        "\nenum declares the same variant name twice",
                        "\nname: ",
                        variants[left].name.encode(),
                    );
                }
                right += 1;
            }
            left += 1;
        }
    }
}
