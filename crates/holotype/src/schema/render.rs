//! Holotype - Schema rendering
//! ===========================
//!
//! Defines the fixed schema graph carried by generic stored types and the
//! exact const renderer used once a complete stored type is concrete.

use super::{
    catalog::{FieldDesc, VariantDesc},
    grammar::{validate_leaf_token, validate_newtype_name, validate_schema_text},
};

/// A stored type's composable logical schema.
///
/// Every node has one fixed Rust type. Generic containers can therefore refer
/// to their children's schemas without allocating a rendered string. A caller
/// materializes the graph only after the complete stored type is concrete.
#[derive(Clone, Copy)]
pub enum Schema {
    /// A project-owned terminal token, such as `u64`.
    Leaf(&'static str),
    /// A nominal wrapper rendered with its definition-qualified name.
    Newtype {
        /// The definition-qualified persistent name.
        name: &'static str,
        /// The wrapped storage schema.
        inner: &'static Schema,
    },
    /// An out-of-line boxed child.
    Boxed(&'static Schema),
    /// A variable-length sequence.
    Sequence(&'static Schema),
    /// An optional child.
    Optional(&'static Schema),
    /// The two sides of a result.
    Result {
        /// The `Ok` schema.
        ok: &'static Schema,
        /// The `Err` schema.
        err: &'static Schema,
    },
    /// A fixed-length sequence.
    Array {
        /// The repeated item schema.
        item: &'static Schema,
        /// The number of items.
        length: usize,
    },
    /// Positional children.
    Tuple(&'static [&'static Schema]),
    /// Named record fields.
    Fields(&'static [FieldDesc]),
    /// Named enum variants.
    Variants(&'static [VariantDesc]),
}

impl Schema {
    /// Constructs a terminal schema.
    pub const fn leaf(token: &'static str) -> Self {
        Self::Leaf(token)
    }

    /// Constructs a nominal wrapper schema.
    pub const fn newtype(name: &'static str, inner: &'static Self) -> Self {
        Self::Newtype { name, inner }
    }

    /// Constructs a boxed schema.
    pub const fn boxed(inner: &'static Self) -> Self {
        Self::Boxed(inner)
    }

    /// Constructs a sequence schema.
    pub const fn sequence(item: &'static Self) -> Self {
        Self::Sequence(item)
    }

    /// Constructs an optional schema.
    pub const fn optional(inner: &'static Self) -> Self {
        Self::Optional(inner)
    }

    /// Constructs an array schema.
    pub const fn array(item: &'static Self, length: usize) -> Self {
        Self::Array { item, length }
    }

    /// Constructs a tuple schema.
    pub const fn tuple(elements: &'static [&'static Self]) -> Self {
        Self::Tuple(elements)
    }

    /// Constructs a record schema from its declared fields.
    pub const fn fields(fields: &'static [FieldDesc]) -> Self {
        Self::Fields(fields)
    }

    /// Constructs an enum schema from its declared variants.
    pub const fn variants(variants: &'static [VariantDesc]) -> Self {
        Self::Variants(variants)
    }

    /// Validates this schema and every schema reachable from it.
    pub const fn validate(&self) {
        let _ = self.rendered_len();
    }

    /// Returns whether equal values can still differ, because a field is a payload.
    pub fn has_payload_field(&self) -> bool {
        match self {
            Self::Leaf(_) => false,
            Self::Newtype { inner, .. }
            | Self::Boxed(inner)
            | Self::Sequence(inner)
            | Self::Optional(inner)
            | Self::Array { item: inner, .. } => inner.has_payload_field(),
            Self::Result { ok, err } => ok.has_payload_field() || err.has_payload_field(),
            Self::Tuple(elements) => elements.iter().any(|element| element.has_payload_field()),
            Self::Fields(fields) => fields
                .iter()
                .any(|field| !field.is_compared() || field.value_schema().has_payload_field()),
            Self::Variants(variants) => variants
                .iter()
                .any(|variant| variant.payload_schema().has_payload_field()),
        }
    }

    /// Returns the exact byte length of this schema's persistent id.
    pub const fn rendered_len(&self) -> usize {
        match self {
            Self::Leaf(token) => {
                validate_leaf_token(token);
                token.len()
            }
            Self::Newtype { name, inner } => {
                validate_newtype_name(name);
                // '!', '(' and ')'.
                3 + name.len() + inner.rendered_len()
            }
            Self::Boxed(inner) => {
                // "box(" and ')'.
                5 + inner.rendered_len()
            }
            Self::Sequence(item) => {
                // '(' and ')'.
                2 + item.rendered_len()
            }
            Self::Optional(inner) => {
                // "?(" and ')'.
                3 + inner.rendered_len()
            }
            Self::Result { ok, err } => {
                // "result(", ',' and ')'.
                9 + ok.rendered_len() + err.rendered_len()
            }
            Self::Array { item, length } => {
                // '(', ';' and ')'.
                3 + item.rendered_len() + decimal_len(*length)
            }
            Self::Tuple(elements) => {
                // '(' and ')'.
                let mut length = 2;
                let mut position = 0;
                while position < elements.len() {
                    if position != 0 {
                        length += 1;
                    }
                    length += elements[position].rendered_len();
                    position += 1;
                }
                if elements.len() == 1 {
                    length += 1;
                }
                length
            }
            Self::Fields(fields) => {
                // '<' and '>'.
                let mut length = 2;
                let mut position = 0;
                while position < fields.len() {
                    if position != 0 {
                        length += 1;
                    }

                    let field = &fields[position];
                    validate_schema_text(field.name().encode(), "schema field name");
                    // '(', the role separator and ')'.
                    length += 3 + field.name().len() + field.value_schema().rendered_len();
                    position += 1;
                }
                length
            }
            Self::Variants(variants) => {
                // '[' and ']'.
                let mut length = 2;
                let mut position = 0;
                while position < variants.len() {
                    if position != 0 {
                        length += 1;
                    }

                    let variant = &variants[position];
                    validate_schema_text(variant.name().encode(), "schema variant name");
                    // ':'.
                    length += 1 + variant.name().len() + variant.payload_schema().rendered_len();
                    position += 1;
                }
                length
            }
        }
    }

    /// Renders this schema into an array of the requested exact length.
    ///
    /// A mismatched length is a const-evaluation failure. Callers should obtain
    /// it from [`rendered_len`](Self::rendered_len).
    pub const fn render_into<const LENGTH: usize>(&self) -> [u8; LENGTH] {
        let mut rendered = [0u8; LENGTH];
        let written = self.render_at(&mut rendered, 0);
        assert_rendered(written, LENGTH);
        rendered
    }

    const fn render_at(&self, rendered: &mut [u8], mut at: usize) -> usize {
        match self {
            Self::Leaf(token) => {
                validate_leaf_token(token);
                write_str(rendered, at, token)
            }
            Self::Newtype { name, inner } => {
                validate_newtype_name(name);
                at = write_byte(rendered, at, b'!');
                at = write_str(rendered, at, name);
                at = write_byte(rendered, at, b'(');
                at = inner.render_at(rendered, at);
                write_byte(rendered, at, b')')
            }
            Self::Boxed(inner) => {
                at = write_str(rendered, at, "box(");
                at = inner.render_at(rendered, at);
                write_byte(rendered, at, b')')
            }
            Self::Sequence(item) => {
                at = write_byte(rendered, at, b'(');
                at = item.render_at(rendered, at);
                write_byte(rendered, at, b')')
            }
            Self::Optional(inner) => {
                at = write_str(rendered, at, "?(");
                at = inner.render_at(rendered, at);
                write_byte(rendered, at, b')')
            }
            Self::Result { ok, err } => {
                at = write_str(rendered, at, "result(");
                at = ok.render_at(rendered, at);
                at = write_byte(rendered, at, b',');
                at = err.render_at(rendered, at);
                write_byte(rendered, at, b')')
            }
            Self::Array { item, length } => {
                at = write_byte(rendered, at, b'(');
                at = item.render_at(rendered, at);
                at = write_byte(rendered, at, b';');
                at = write_usize(rendered, at, *length);
                write_byte(rendered, at, b')')
            }
            Self::Tuple(elements) => {
                at = write_byte(rendered, at, b'(');
                let mut position = 0;
                while position < elements.len() {
                    if position != 0 {
                        at = write_byte(rendered, at, b',');
                    }
                    at = elements[position].render_at(rendered, at);
                    position += 1;
                }
                if elements.len() == 1 {
                    at = write_byte(rendered, at, b',');
                }
                write_byte(rendered, at, b')')
            }
            Self::Fields(fields) => {
                at = write_byte(rendered, at, b'<');
                let mut position = 0;
                while position < fields.len() {
                    if position != 0 {
                        at = write_byte(rendered, at, b',');
                    }

                    let field = &fields[position];
                    validate_schema_text(field.name().encode(), "schema field name");
                    at = write_byte(rendered, at, b'(');
                    at = write_str(rendered, at, field.name().encode());
                    at = write_byte(rendered, at, if field.is_compared() { b':' } else { b'|' });
                    at = field.value_schema().render_at(rendered, at);
                    at = write_byte(rendered, at, b')');
                    position += 1;
                }
                write_byte(rendered, at, b'>')
            }
            Self::Variants(variants) => {
                at = write_byte(rendered, at, b'[');
                let mut position = 0;
                while position < variants.len() {
                    if position != 0 {
                        at = write_byte(rendered, at, b'|');
                    }

                    let variant = &variants[position];
                    validate_schema_text(variant.name().encode(), "schema variant name");
                    at = write_str(rendered, at, variant.name().encode());
                    at = write_byte(rendered, at, b':');
                    at = variant.payload_schema().render_at(rendered, at);
                    position += 1;
                }
                write_byte(rendered, at, b']')
            }
        }
    }
}

const fn decimal_len(mut value: usize) -> usize {
    let mut length = 1;
    while value >= 10 {
        value /= 10;
        length += 1;
    }
    length
}

const fn write_usize(rendered: &mut [u8], mut at: usize, value: usize) -> usize {
    let mut divisor = 1;
    while value / divisor >= 10 {
        divisor *= 10;
    }

    loop {
        at = write_byte(rendered, at, b'0' + ((value / divisor) % 10) as u8);
        if divisor == 1 {
            return at;
        }
        divisor /= 10;
    }
}

const fn write_str(rendered: &mut [u8], mut at: usize, text: &str) -> usize {
    let text = text.as_bytes();
    let mut index = 0;
    while index < text.len() {
        at = write_byte(rendered, at, text[index]);
        index += 1;
    }
    at
}

const fn write_byte(rendered: &mut [u8], at: usize, byte: u8) -> usize {
    if at == rendered.len() {
        ::const_panic::concat_panic!(
            "\nrendered schema id is longer than its measured length",
            "\nmeasured: ",
            rendered.len(),
        );
    }
    rendered[at] = byte;
    at + 1
}

const fn assert_rendered(written: usize, expected: usize) {
    ::const_panic::concat_assert!(
        written == expected,
        "\nrendered schema id length does not match its measured length",
        "\nmeasured: ",
        expected,
        "\nrendered: ",
        written,
    );
}

/// Materializes the exact persistent schema id for a concrete stored type.
#[macro_export]
macro_rules! schema_id {
    ($stored:ty) => {{
        use $crate::schema::__private as __schema;
        const __SCHEMA: &'static __schema::Schema = <$stored as $crate::logical::Storable>::SCHEMA;
        const __LENGTH: usize = __SCHEMA.rendered_len();
        const __RENDERED: [u8; __LENGTH] = __SCHEMA.render_into::<__LENGTH>();
        __schema::finish(&__RENDERED)
    }};
}

/// Borrows a rendered id after checking that it is valid UTF-8.
pub const fn finish(rendered: &'static [u8]) -> &'static str {
    match core::str::from_utf8(rendered) {
        Ok(id) => id,
        Err(_) => panic!("rendered schema id is not valid UTF-8"),
    }
}
