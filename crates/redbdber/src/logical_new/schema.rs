use super::*;

const fn is_schema_delimiter(byte: u8) -> bool {
    matches!(
        byte,
        b'!' | b'('
            | b')'
            | b'?'
            | b';'
            | b','
            | b':'
            | b'<'
            | b'>'
            | b'['
            | b']'
            | b'|'
            | b'{'
            | b'}'
    )
}

const fn decode_utf8(bytes: &[u8], index: usize) -> (u32, usize) {
    let first = bytes[index] as u32;
    if first < 0x80 {
        (first, 1)
    } else if first < 0xe0 {
        (((first & 0x1f) << 6) | (bytes[index + 1] as u32 & 0x3f), 2)
    } else if first < 0xf0 {
        (
            ((first & 0x0f) << 12)
                | ((bytes[index + 1] as u32 & 0x3f) << 6)
                | (bytes[index + 2] as u32 & 0x3f),
            3,
        )
    } else {
        (
            ((first & 0x07) << 18)
                | ((bytes[index + 1] as u32 & 0x3f) << 12)
                | ((bytes[index + 2] as u32 & 0x3f) << 6)
                | (bytes[index + 3] as u32 & 0x3f),
            4,
        )
    }
}

const fn is_whitespace_or_control(character: u32) -> bool {
    character <= 0x1f
        || (character >= 0x7f && character <= 0x9f)
        || character == 0x20
        || character == 0xa0
        || character == 0x1680
        || (character >= 0x2000 && character <= 0x200a)
        || character == 0x2028
        || character == 0x2029
        || character == 0x202f
        || character == 0x205f
        || character == 0x3000
}

const fn validate_schema_text(text: &str, description: &str) {
    let bytes = text.as_bytes();
    if bytes.is_empty() {
        ::const_panic::concat_panic!("\n", description, " must not be empty");
    }

    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        if is_schema_delimiter(byte) || byte == b'#' {
            ::const_panic::concat_panic!(
                "\n",
                description,
                " contains a reserved schema character",
                "\nvalue: ",
                text,
                "\nbyte index: ",
                index,
                "\nbyte: ",
                byte,
            );
        }

        let (character, width) = decode_utf8(bytes, index);
        if is_whitespace_or_control(character) {
            ::const_panic::concat_panic!(
                "\n",
                description,
                " contains whitespace or a control character",
                "\nvalue: ",
                text,
                "\nbyte index: ",
                index,
            );
        }
        index += width;
    }
}

impl Field<'_> {
    pub(super) const fn validate_schema_name(&self) {
        validate_schema_text(self.encode(), "schema field or variant name");
    }
}

/// A type's persistent schema id.
///
/// Implemented by every shape below and by each stored type, so a shape's
/// member may be either another shape or a stored type. A trait rather than a
/// generic because a member is reached through a type parameter, and an
/// inherent method on a generic is not reachable that way; the shape types
/// below carry everything a wrapper would have.
///
/// A stored type's implementation names exactly one shape and does nothing
/// else, so a type cannot render as two shapes and nothing selects a shape on
/// its behalf.
pub trait SchemaId {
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

            let (character, width) = decode_utf8(bytes, index);
            if is_whitespace_or_control(character) {
                ::const_panic::concat_panic!(
                    "\nschema newtype name contains whitespace or a control character",
                    "\nname: ",
                    name,
                    "\nbyte index: ",
                    index,
                );
            }
            index += width;
        }
    }
}

impl<Name, Inner> SchemaId for Newtype<Name, Inner>
where
    Name: tstr::IsTStr + ?Sized,
    Inner: SchemaId + ?Sized,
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

impl<Inner: SchemaId + ?Sized> SchemaId for Boxed<Inner> {
    fn write_schema_id(output: &mut String) {
        output.push_str("box(");
        Inner::write_schema_id(output);
        output.push(')');
    }
}

/// A repeated child whose length is not part of the schema, rendered as
/// `(inner)`.
pub struct Sequence<Item: ?Sized>(PhantomData<fn() -> *const Item>);

impl<Item: SchemaId + ?Sized> SchemaId for Sequence<Item> {
    fn write_schema_id(output: &mut String) {
        output.push('(');
        Item::write_schema_id(output);
        output.push(')');
    }
}

/// An optional child, rendered as `?(inner)`.
pub struct Optional<Inner: ?Sized>(PhantomData<fn() -> *const Inner>);

impl<Inner: SchemaId + ?Sized> SchemaId for Optional<Inner> {
    fn write_schema_id(output: &mut String) {
        output.push_str("?(");
        Inner::write_schema_id(output);
        output.push(')');
    }
}

/// A fixed-length repeated child, rendered as `(inner;length)`.
pub struct Array<Item: ?Sized, const LENGTH: u64>(PhantomData<fn() -> *const Item>);

impl<Item: SchemaId + ?Sized, const LENGTH: u64> SchemaId for Array<Item, LENGTH> {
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

impl<Owner: FieldsSchema + ?Sized> SchemaId for Fields<Owner> {
    fn write_schema_id(output: &mut String) {
        const { assert_unique_field_names::<Owner>() };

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

impl<Owner: VariantsSchema + ?Sized> SchemaId for Variants<Owner> {
    fn write_schema_id(output: &mut String) {
        const { assert_unique_variant_names::<Owner>() };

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
pub trait TupleSchema: 'static {
    const ELEMENTS: &'static [ElementDesc];
}

/// One positional element of a tuple, with its type erased.
pub struct ElementDesc {
    write_id: fn(&mut String),
}

impl ElementDesc {
    /// Describes an element stored as `T`.
    pub const fn of<T: SchemaId + ?Sized>() -> Self {
        Self {
            write_id: <T as SchemaId>::write_schema_id,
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
pub trait VariantSchema<Name: tstr::IsTStr + ?Sized> {
    /// The variant's stored payload shape.
    type Payload: SchemaId + ?Sized;
}

/// An enum's variants, in declared order.
///
/// The counterpart of [`FieldsSchema`](super::fields::FieldsSchema): variant
/// declaration order is the comparison order of the discriminants and is
/// recorded in the persistent id.
pub trait VariantsSchema: 'static {
    const VARIANTS: &'static [VariantDesc<Self>];
}

/// One variant of `Owner` in its declared position, with its payload erased.
pub struct VariantDesc<Owner: ?Sized> {
    name: Field<'static>,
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
            name: super::fields::field_name::<Name>(),
            write_payload_id:
                <<Owner as VariantSchema<Name>>::Payload as SchemaId>::write_schema_id,
            owner: PhantomData,
        }
    }

    /// Returns the persistent variant name.
    pub const fn name(&self) -> &Field<'static> {
        &self.name
    }

    /// Appends this variant's payload schema id to `output`.
    pub fn write_payload_id(&self, output: &mut String) {
        (self.write_payload_id)(output)
    }
}

/// Rejects an enum that declares one variant name twice.
pub const fn assert_unique_variant_names<Owner: VariantsSchema + ?Sized>() {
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
