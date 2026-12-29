//! Holobase - Schema rendering
//! ===========================
//!
//! Defines [`Schema`] and renders it as text when compiling.

use super::{
    catalog::{FieldDesc, VariantDesc},
    grammar::validate_leaf_token,
};

/// The structure of a stored type. Rendered as text, it is the type's schema id.
///
/// In the examples, `T`, `U` and `E` stand for the schema ids of those types.
#[derive(Clone, Copy)]
pub enum Schema {
    /// A type without parts is a single word, such as `u64`, or `unit` for `()`.
    Leaf(&'static str),
    /// `Box<T>` is `box(T)`.
    Boxed(&'static Schema),
    /// `Vec<T>` is `(T)`.
    Sequence(&'static Schema),
    /// `Option<T>` is `?(T)`.
    Optional(&'static Schema),
    /// `Result<T, E>` is `result(T,E)`.
    Result {
        ok: &'static Schema,
        err: &'static Schema,
    },
    /// `[T; 4]` is `(T;4)`.
    Array {
        item: &'static Schema,
        length: usize,
    },
    /// `(T, U)` is `(T,U)`, and `(T,)` is `(T,)`.
    Tuple(&'static [&'static Schema]),
    /// A struct with the fields `a: T` and `b: U` is `<(a:T),(b:U)>`.
    Fields(&'static [FieldDesc]),
    /// An enum with the variants `A(T)` and `B` is `[A:(T,)|B:unit]`.
    Variants(&'static [VariantDesc]),
}

impl Schema {
    /// The length of the schema id in bytes.
    pub const fn rendered_len(&self) -> usize {
        match self {
            Self::Leaf(token) => {
                validate_leaf_token(token);
                token.len()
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
                    // '(', ':' and ')'.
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
                    // ':'.
                    length += 1 + variant.name().len() + variant.payload_schema().rendered_len();
                    position += 1;
                }
                length
            }
        }
    }

    /// Renders the schema id. `LENGTH` must be its
    /// [`rendered_len`](Self::rendered_len).
    pub const fn render_into<const LENGTH: usize>(&self) -> [u8; LENGTH] {
        let mut rendered = [0u8; LENGTH];
        let written = self.render_at(&mut rendered, 0);
        assert_rendered(written, LENGTH);
        rendered
    }

    const fn render_at(&self, rendered: &mut [u8], mut at: usize) -> usize {
        match self {
            Self::Leaf(token) => write_str(rendered, at, token),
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
                    at = write_byte(rendered, at, b'(');
                    at = write_str(rendered, at, field.name().encode());
                    at = write_byte(rendered, at, b':');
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

/// The schema id of a type: the text that redb stores as the type of a column. For
/// example, `schema_id!(Option<u8>)` is `"?(u8)"`.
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
