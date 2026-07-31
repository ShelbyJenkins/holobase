//! RedbDber - Record fields
//! =========================
//!
//! Declares a record's named fields and their order. A field is declared by one
//! [`FieldSchema`] implementation keyed by the field's type-level name, and a
//! record's order is one [`FieldsSchema::FIELDS`] slice of [`FieldDesc`].
//!
//! Splitting the two is what keeps this small. Declaration answers "what is the
//! field named `email`", which is a lookup and wants to be keyed by name.
//! Ordering answers "which field comes first", which is a list and wants to be
//! a list. Neither job needs the other's shape, and neither needs a type-level
//! linked list to walk.
//!
//! [`schema`](super::schema) owns rendering a type's schema id and reads
//! `FIELDS` to do it. Comparison never reads `FIELDS`: `#[redbdber]` knows the
//! order at expansion time and emits a straight-line comparator, so the
//! comparison path stays fully monomorphized. `FIELDS` records that the order
//! exists so it lands in the persistent id; it does not implement it.
//!
//! [`FieldSchema`] also owns the archived projection. Keeping both projections
//! beside the value type makes one implementation the complete declaration of
//! a named field.

use super::*;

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
    note = "fields are declared by `#[redbdber]` on the record; check the spelling"
)]
pub trait FieldSchema<Name: tstr::IsTStr + ?Sized>: Storable {
    /// The field's stored value type.
    type Value: Storable;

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

/// One field of `Owner` in its declared position, with its value type erased.
///
/// Erasure is what makes the order a plain slice. The value type survives as
/// `write_value_id`, which can only have come from the declared
/// [`FieldSchema::Value`], so an entry cannot claim a schema its field does not
/// have.
pub struct FieldDesc<Owner: ?Sized> {
    name: Ident<'static>,
    compared: bool,
    write_value_id: fn(&mut String),
    owner: core::marker::PhantomData<fn(&Owner)>,
}

impl<Owner: ?Sized> FieldDesc<Owner> {
    /// Declares that comparison reads this field.
    ///
    /// The field's value type must be [`Ordered`]. A compared field whose type
    /// compares `Equal` for everything would silently contribute nothing to the
    /// record's order while still making the record look ordered.
    pub const fn compared<Name>() -> Self
    where
        Owner: FieldSchema<Name>,
        Name: tstr::IsTStr + ?Sized,
        FieldValue<Owner, Name>: Orderable,
    {
        Self {
            name: Ident::from_type_name::<Name>(),
            compared: true,
            write_value_id: <FieldValue<Owner, Name> as Storable>::write_schema_id,
            owner: core::marker::PhantomData,
        }
    }

    /// Declares that comparison skips this field.
    pub const fn payload<Name>() -> Self
    where
        Owner: FieldSchema<Name>,
        Name: tstr::IsTStr + ?Sized,
    {
        Self {
            name: Ident::from_type_name::<Name>(),
            compared: false,
            write_value_id: <FieldValue<Owner, Name> as Storable>::write_schema_id,
            owner: core::marker::PhantomData,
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

    /// Appends this field's value schema id to `output`.
    pub fn write_value_id(&self, output: &mut String) {
        (self.write_value_id)(output)
    }
}

/// A record's fields, in comparison order.
///
/// The slice is the sole ordering. Reordering comparison is reordering these
/// lines, and whether comparison reads a field is stated here rather than on
/// the field, because it is a property of the record's order and not of the
/// field itself.
pub trait FieldsSchema: Sealed + 'static {
    const FIELDS: &'static [FieldDesc<Self>];
}

/// The checks a record's descriptor list has to pass.
///
/// These read `Owner::FIELDS`, which is a list of these, so they belong to the
/// descriptor rather than to a free function beside it. An inherent impl also
/// keeps them `const`, which a trait cannot, and keeps them out of reach of the
/// records they check: a record supplies the list and this crate supplies the
/// judgement of it.
impl<Owner: FieldsSchema + ?Sized> FieldDesc<Owner> {
    /// Rejects a record that declares one name twice.
    ///
    /// A duplicate would render an ambiguous id and give two fields the same
    /// index target. [`Fields`](super::schema::Fields) evaluates this for every
    /// record it renders, so no record reaches storage unchecked.
    pub const fn assert_unique_names() {
        let fields = Owner::FIELDS;

        let mut left = 0;
        while left < fields.len() {
            let mut right = left + 1;
            while right < fields.len() {
                if fields[left].name.const_eq(&fields[right].name) {
                    const_panic::concat_panic!(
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

    /// Rejects an [`Ordered`] record that compares nothing.
    ///
    /// A record with no compared field returns `Equal` for every pair of stored
    /// values, which redb reads as one key. Nothing here rejects the record
    /// itself, only its claim to an order: as an ordinary table's value it is
    /// never compared and remains legal.
    pub const fn assert_any_compared() {
        let fields = Owner::FIELDS;

        let mut position = 0;
        while position < fields.len() {
            if fields[position].compared {
                return;
            }
            position += 1;
        }

        const_panic::concat_panic!(
            "\nrecord claims an order but declares no compared field",
            "\nfield count: ",
            fields.len(),
        );
    }

    /// Rejects a record whose descriptor list has an unexpected length.
    pub const fn assert_count<const COUNT: usize>() {
        let actual = Owner::FIELDS.len();
        ::const_panic::concat_assert!(
            actual == COUNT,
            "\nrecord field count does not match its declaration",
            "\nexpected: ",
            COUNT,
            "\nactual: ",
            actual,
        );
    }

    /// Rejects a record whose descriptor list has an unexpected compared count.
    pub const fn assert_compared_count<const COUNT: usize>() {
        let fields = Owner::FIELDS;
        let mut actual = 0;
        let mut position = 0;

        while position < fields.len() {
            if fields[position].compared {
                actual += 1;
            }
            position += 1;
        }

        ::const_panic::concat_assert!(
            actual == COUNT,
            "\nrecord compared field count does not match its declaration",
            "\nexpected: ",
            COUNT,
            "\nactual: ",
            actual,
        );
    }

    /// Checks a complete field catalog's names and expected counts.
    pub const fn assert_all<const FIELD_COUNT: usize, const COMPARED_COUNT: usize>() {
        Self::assert_unique_names();
        Self::assert_count::<FIELD_COUNT>();
        Self::assert_compared_count::<COMPARED_COUNT>();
    }

    /// Checks one descriptor's persistent name, position, and compared role.
    pub const fn assert_at<Name, const POSITION: usize, const COMPARED: bool>()
    where
        Owner: FieldSchema<Name>,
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
