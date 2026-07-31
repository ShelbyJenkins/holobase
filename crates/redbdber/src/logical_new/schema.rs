use super::*;
use crate::identity::grammar::{
    is_schema_delimiter, is_whitespace_or_control, validate_schema_text,
};

/// A type's persistent schema id.
///
/// Implemented by the schema-description shapes below. A stored type names one
/// shape through [`Storable::Schema`], while schema-only composition remains in
/// this trait. This keeps representation-bearing types under `Storable` without
/// requiring schema-description types to implement storage behavior.
pub trait SchemaId: Sealed {
    /// Appends this id to `output`.
    ///
    /// The writing form is the primitive so that a nested member costs no
    /// intermediate allocation.
    fn write_schema_id(output: &mut String);

    /// Renders this id.
    fn schema_id() -> String {
        let mut output = String::new();
        Self::write_schema_id(&mut output);
        output
    }
}

// ------------------------------------------------------------------------- //
// Shapes
// ------------------------------------------------------------------------- //
//
// Each shape is a type whose parameters are its members and whose
// implementation owns its delimiters, so no caller can supply the punctuation
// and a member always travels with the shape containing it.

/// A project-owned terminal token, such as `u64`.
pub struct Leaf<Token: ?Sized>(PhantomData<fn() -> *const Token>);

impl<Token: ?Sized> Sealed for Leaf<Token> {}

impl<Token: tstr::IsTStr + ?Sized> Leaf<Token> {
    const fn validate_token() {
        let token = Token::STR;
        validate_schema_text(token, "schema leaf token");

        let bytes = token.as_bytes();
        let is_box = bytes.len() == 3 && bytes[0] == b'b' && bytes[1] == b'o' && bytes[2] == b'x';
        let is_order = bytes.len() == 5
            && bytes[0] == b'o'
            && bytes[1] == b'r'
            && bytes[2] == b'd'
            && bytes[3] == b'e'
            && bytes[4] == b'r';
        let is_payload = bytes.len() == 7
            && bytes[0] == b'p'
            && bytes[1] == b'a'
            && bytes[2] == b'y'
            && bytes[3] == b'l'
            && bytes[4] == b'o'
            && bytes[5] == b'a'
            && bytes[6] == b'd';

        if is_box || is_order || is_payload {
            ::const_panic::concat_panic!(
                "\nschema leaf token is reserved by the schema grammar",
                "\ntoken: ",
                token,
            );
        }
    }
}

impl<Token: tstr::IsTStr + ?Sized> SchemaId for Leaf<Token> {
    fn write_schema_id(output: &mut String) {
        const { Self::validate_token() };

        output.push_str(Token::STR);
    }
}

/// A nominal wrapper, rendered as `!name(inner)`.
///
/// `Name` is definition-qualified, which is what makes the wrapper nominal.
pub struct Newtype<Name: ?Sized, Inner: ?Sized>(PhantomData<fn() -> (*const Name, *const Inner)>);

impl<Name: ?Sized, Inner: ?Sized> Sealed for Newtype<Name, Inner> {}

impl<Name, Inner> Newtype<Name, Inner>
where
    Name: tstr::IsTStr + ?Sized,
    Inner: ?Sized,
{
    const fn validate_name() {
        let name = Name::STR;
        let bytes = name.as_bytes();
        if bytes.is_empty() {
            ::const_panic::concat_panic!("\nschema newtype name must not be empty");
        }

        let mut index = 0;
        let mut segment_start = 0;
        while index < bytes.len() {
            let byte = bytes[index];
            if byte == b':' {
                if index == segment_start || index + 1 >= bytes.len() || bytes[index + 1] != b':' {
                    ::const_panic::concat_panic!(
                        "\nschema newtype name must use '::' between non-empty path segments",
                        "\nname: ",
                        name,
                        "\nbyte index: ",
                        index,
                    );
                }

                index += 2;
                segment_start = index;
                if segment_start == bytes.len() {
                    ::const_panic::concat_panic!(
                        "\nschema newtype name must not end with '::'",
                        "\nname: ",
                        name,
                    );
                }
                continue;
            }

            if (byte != b':' && is_schema_delimiter(byte)) || byte == b'#' {
                ::const_panic::concat_panic!(
                    "\nschema newtype name contains a reserved schema character",
                    "\nname: ",
                    name,
                    "\nbyte index: ",
                    index,
                    "\nbyte: ",
                    byte,
                );
            }

            if is_whitespace_or_control(byte) {
                ::const_panic::concat_panic!(
                    "\nschema newtype name contains whitespace or a control character",
                    "\nname: ",
                    name,
                    "\nbyte index: ",
                    index,
                );
            }
            index += 1;
        }
    }
}

impl<Name, Inner> SchemaId for Newtype<Name, Inner>
where
    Name: tstr::IsTStr + ?Sized,
    Inner: Storable,
{
    fn write_schema_id(output: &mut String) {
        const { Self::validate_name() };

        output.push('!');
        output.push_str(Name::STR);
        output.push('(');
        Inner::write_schema_id(output);
        output.push(')');
    }
}

/// An out-of-line boxed child, rendered as `box(inner)`.
pub struct Boxed<Inner: ?Sized>(PhantomData<fn() -> *const Inner>);

impl<Inner: ?Sized> Sealed for Boxed<Inner> {}

impl<Inner: Storable> SchemaId for Boxed<Inner> {
    fn write_schema_id(output: &mut String) {
        output.push_str("box(");
        Inner::write_schema_id(output);
        output.push(')');
    }
}

/// A repeated child whose length is not part of the schema, rendered as
/// `(inner)`.
pub struct Sequence<Item: ?Sized>(PhantomData<fn() -> *const Item>);

impl<Item: ?Sized> Sealed for Sequence<Item> {}

impl<Item: Storable> SchemaId for Sequence<Item> {
    fn write_schema_id(output: &mut String) {
        output.push('(');
        Item::write_schema_id(output);
        output.push(')');
    }
}

/// An optional child, rendered as `?(inner)`.
pub struct Optional<Inner: ?Sized>(PhantomData<fn() -> *const Inner>);

impl<Inner: ?Sized> Sealed for Optional<Inner> {}

impl<Inner: Storable> SchemaId for Optional<Inner> {
    fn write_schema_id(output: &mut String) {
        output.push_str("?(");
        Inner::write_schema_id(output);
        output.push(')');
    }
}

/// A fixed-length repeated child, rendered as `(inner;length)`.
pub struct Array<Item: ?Sized, const LENGTH: usize>(PhantomData<fn() -> *const Item>);

impl<Item: ?Sized, const LENGTH: usize> Sealed for Array<Item, LENGTH> {}

impl<Item: Storable, const LENGTH: usize> SchemaId for Array<Item, LENGTH> {
    fn write_schema_id(output: &mut String) {
        output.push('(');
        Item::write_schema_id(output);
        output.push(';');
        output.push_str(&LENGTH.to_string());
        output.push(')');
    }
}

/// Positional children, rendered as `()`, `(u8,)`, or `(u8,string)`.
///
/// A one-element tuple keeps a trailing comma so it cannot be read back as a
/// parenthesized single schema.
pub struct Tuple<Elements: ?Sized>(PhantomData<fn() -> *const Elements>);

impl<Elements: ?Sized> Sealed for Tuple<Elements> {}

impl<Elements: TupleSchema + ?Sized> SchemaId for Tuple<Elements> {
    fn write_schema_id(output: &mut String) {
        output.push('(');
        for (position, element) in Elements::ELEMENTS.iter().enumerate() {
            if position != 0 {
                output.push(',');
            }
            element.write_id(output);
        }
        if Elements::ELEMENTS.len() == 1 {
            output.push(',');
        }
        output.push(')');
    }
}

/// Named fields, rendered as `<(name:id),...>`, where a field comparison skips
/// renders `(name|id)` instead of `(name:id)`.
pub struct Fields<Owner: ?Sized>(PhantomData<fn() -> *const Owner>);

impl<Owner: ?Sized> Sealed for Fields<Owner> {}

impl<Owner: FieldsSchema + ?Sized> SchemaId for Fields<Owner> {
    fn write_schema_id(output: &mut String) {
        const { FieldDesc::<Owner>::assert_unique_names() };

        output.push('<');
        for (position, field) in Owner::FIELDS.iter().enumerate() {
            if position != 0 {
                output.push(',');
            }

            output.push('(');
            output.push_str(field.name().encode());
            output.push(if field.is_compared() { ':' } else { '|' });
            field.write_value_id(output);
            output.push(')');
        }
        output.push('>');
    }
}

/// Named variants and their payloads, rendered as `[name:id|...]`.
pub struct Variants<Owner: ?Sized>(PhantomData<fn() -> *const Owner>);

impl<Owner: ?Sized> Sealed for Variants<Owner> {}

impl<Owner: VariantsSchema + ?Sized> SchemaId for Variants<Owner> {
    fn write_schema_id(output: &mut String) {
        const { VariantDesc::<Owner>::assert_unique_names() };

        output.push('[');
        for (position, variant) in Owner::VARIANTS.iter().enumerate() {
            if position != 0 {
                output.push('|');
            }
            output.push_str(variant.name().encode());
            output.push(':');
            variant.write_payload_id(output);
        }
        output.push(']');
    }
}

// `FieldsSchema` lives in [`fields`](super::fields) with the field declarations
// it orders. [`Fields`] is only one of its readers. `TupleSchema` and
// `VariantsSchema` are declared below because, unlike fields, nothing outside
// rendering reads them yet.

/// A tuple's positional elements.
///
/// Positional members have no names to be keyed by, so an element carries only
/// its schema. Native tuple arities implement this in
/// [`native`](super::native).
pub trait TupleSchema: Sealed + 'static {
    const ELEMENTS: &'static [ElementDesc];
}

/// One positional element of a tuple, with its type erased.
pub struct ElementDesc {
    write_id: fn(&mut String),
}

impl ElementDesc {
    /// Describes an element stored as `T`.
    pub const fn of<T: Storable>() -> Self {
        Self {
            write_id: <T as Storable>::write_schema_id,
        }
    }

    /// Appends this element's schema id to `output`.
    pub fn write_id(&self, output: &mut String) {
        (self.write_id)(output)
    }
}

/// One declared variant of an enum, keyed by its persistent name.
///
/// The mirror of [`FieldSchema`](super::fields::FieldSchema) for enums: the
/// implementation is the only declaration of the variant's payload, so a
/// variant list can name a variant but cannot invent its shape. A unit variant
/// declares `Payload = Leaf<TS!(unit)>`.
#[diagnostic::on_unimplemented(
    message = "`{Self}` has no variant with this name",
    label = "no such variant on this enum"
)]
pub trait VariantSchema<Name: tstr::IsTStr + ?Sized>: Sealed {
    /// The variant's stored payload shape.
    type Payload: SchemaId + ?Sized;
}

/// An enum's variants, in declared order.
///
/// The counterpart of [`FieldsSchema`](super::fields::FieldsSchema): variant
/// declaration order is the comparison order of the discriminants and is
/// recorded in the persistent id.
pub trait VariantsSchema: Sealed + 'static {
    const VARIANTS: &'static [VariantDesc<Self>];
}

/// One variant of `Owner` in its declared position, with its payload erased.
pub struct VariantDesc<Owner: ?Sized> {
    name: Ident<'static>,
    write_payload_id: fn(&mut String),
    owner: PhantomData<fn(&Owner)>,
}

impl<Owner: ?Sized> VariantDesc<Owner> {
    /// Describes the variant named `Name`, taking its payload from the owner's
    /// [`VariantSchema`] implementation.
    pub const fn of<Name>() -> Self
    where
        Owner: VariantSchema<Name>,
        Name: tstr::IsTStr + ?Sized,
    {
        Self {
            name: Ident::from_type_name::<Name>(),
            write_payload_id:
                <<Owner as VariantSchema<Name>>::Payload as SchemaId>::write_schema_id,
            owner: PhantomData,
        }
    }

    /// Returns the persistent variant name.
    pub const fn name(&self) -> &Ident<'static> {
        &self.name
    }

    /// Appends this variant's payload schema id to `output`.
    pub fn write_payload_id(&self, output: &mut String) {
        (self.write_payload_id)(output)
    }
}

/// The check an enum's variant list has to pass.
///
/// Inherent for the same reason [`FieldDesc`](super::fields::FieldDesc)'s
/// checks are: it reads a list of these, it stays `const`, and the enum being
/// checked cannot supply it.
impl<Owner: VariantsSchema + ?Sized> VariantDesc<Owner> {
    /// Rejects an enum that declares one variant name twice.
    ///
    /// A duplicate would render an ambiguous id and give two variants the same
    /// discriminant position. [`Variants`] evaluates this for every enum it
    /// renders, so no enum reaches storage unchecked.
    pub const fn assert_unique_names() {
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
