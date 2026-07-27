//! RedbDber - Logical schema
//! ==========================
//!
//! Defines the persistent logical schema vocabulary and renderer. A schema
//! records the complete stored shape plus occurrence metadata for payload
//! exclusion and non-default local comparison precedence.

use crate::field::{Field, FieldErr};

/// Persistent logical type schema.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[doc(hidden)]
pub enum Schema {
    /// A nominal root wrapper, rendered as `!name(inner)`, such as
    /// `!domain::UserId(u64)`.
    Newtype(&'static str, &'static Schema),
    /// A project-owned terminal token, rendered directly, such as `u64`.
    Leaf(&'static str),
    /// An out-of-line boxed child, rendered as `box(inner)`, such as `box(u8)`.
    Boxed(&'static Schema),
    /// A repeated child whose length is not part of the schema, rendered as `(inner)`, such as
    /// `(u8)`.
    Sequence(&'static Schema),
    /// An optional child, rendered as `?(inner)`, such as `?(string)`.
    Optional(&'static Schema),
    /// A fixed-length repeated child, rendered as `(inner;length)`, such as `(u8;4)`.
    Array(u64, &'static Schema),
    /// Positional children in declaration order, rendered as `()`, `(u8,)`, or `(u8,string)`.
    Tuple(&'static [&'static Schema]),
    /// Named fields, rendered as `<(name:schema),...>`, such as `<(id:u64),(name:string)>`.
    Fields(&'static [SchemaEntry]),
    /// Named variants and their payloads, rendered as `[name:schema|...]`, such as
    /// `[None:unit|Some:(u8,)]`.
    Variants(&'static [SchemaEntry]),
    /// A stored child occurrence in a sibling group whose resolved comparison
    /// order differs from declaration order. The integer is its local rank. Renders as
    /// `order(rank,inner)`, such as `order(1,u64)`.
    Order(u64, &'static Schema),
    /// A stored child occurrence excluded from comparison, rendered as `payload(inner)`, such as
    /// `payload(string)`.
    Payload(&'static Schema),
}

/// One named field or variant schema member.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[doc(hidden)]
pub struct SchemaEntry {
    /// Persistent field or variant name.
    name: Field,
    /// Schema of the field or variant payload.
    schema: &'static Schema,
}

impl SchemaEntry {
    #[doc(hidden)]
    pub const fn try_new(name: &str, schema: &'static Schema) -> Result<Self, FieldErr> {
        match Field::try_new(name) {
            Ok(name) => Ok(Self { name, schema }),
            Err(error) => Err(error),
        }
    }

    pub const fn name(&self) -> &Field {
        &self.name
    }

    pub const fn schema(&self) -> &'static Schema {
        self.schema
    }
}

impl Schema {
    /// Validates every text component before this schema becomes persistent.
    ///
    /// This is a `const` operation so generated schemas fail at their eager
    /// admission witnesses instead of reaching table creation at runtime.
    #[doc(hidden)]
    pub const fn validate(&self) {
        match self {
            Self::Newtype(name, inner) => {
                Self::validate_newtype_name(name);
                inner.validate();
            }
            Self::Leaf(token) => Self::validate_leaf(token),
            Self::Boxed(inner)
            | Self::Sequence(inner)
            | Self::Optional(inner)
            | Self::Payload(inner) => inner.validate(),
            Self::Array(_, inner) | Self::Order(_, inner) => inner.validate(),
            Self::Tuple(elements) => {
                let mut index = 0;
                while index < elements.len() {
                    elements[index].validate();
                    index += 1;
                }
            }
            Self::Fields(entries) | Self::Variants(entries) => {
                let mut index = 0;
                while index < entries.len() {
                    Self::validate_entry_name(entries[index].name.encode());
                    entries[index].schema.validate();
                    index += 1;
                }
            }
        }
    }

    /// Renders this schema as the persistent payload for its owning ID.
    ///
    /// Every composite construct renders as one balanced delimited group.
    /// Terminals are non-empty and contain no grammar characters. The payload
    /// grammar reserves `!`, `(`, `)`, `?`, `;`, `,`, `:`, `<`, `>`, `[`,
    /// `]`, and `|`; the `box`, `order`, and `payload` tokens and ID envelopes
    /// are also reserved.
    pub fn render(&self) -> String {
        self.validate();
        self.render_validated()
    }

    fn render_validated(&self) -> String {
        match self {
            Self::Newtype(name, inner) => {
                format!("!{name}({})", inner.render_validated())
            }
            Self::Leaf(token) => (*token).to_owned(),
            Self::Boxed(inner) => format!("box({})", inner.render_validated()),
            Self::Sequence(inner) => format!("({})", inner.render_validated()),
            Self::Optional(inner) => format!("?({})", inner.render_validated()),
            Self::Array(length, inner) => {
                format!("({};{})", inner.render_validated(), length)
            }
            Self::Tuple(elements) => {
                let inner = elements
                    .iter()
                    .map(|element| element.render_validated())
                    .collect::<Vec<_>>()
                    .join(",");

                if elements.len() == 1 {
                    format!("({inner},)")
                } else {
                    format!("({inner})")
                }
            }
            Self::Fields(entries) => format!(
                "<{}>",
                entries
                    .iter()
                    .map(|entry| {
                        format!(
                            "({}:{})",
                            entry.name.encode(),
                            entry.schema.render_validated()
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(",")
            ),
            Self::Variants(entries) => format!(
                "[{}]",
                entries
                    .iter()
                    .map(|entry| {
                        format!(
                            "{}:{}",
                            entry.name.encode(),
                            entry.schema.render_validated()
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("|")
            ),
            Self::Order(position, inner) => {
                format!("order({position},{})", inner.render_validated())
            }
            Self::Payload(inner) => format!("payload({})", inner.render_validated()),
        }
    }

    const fn validate_leaf(token: &str) {
        Self::validate_text(token, "schema leaf token");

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

    const fn validate_entry_name(name: &str) {
        Self::validate_text(name, "schema field or variant name");
    }

    const fn validate_text(text: &str, description: &str) {
        let bytes = text.as_bytes();
        if bytes.is_empty() {
            ::const_panic::concat_panic!("\n", description, " must not be empty");
        }

        let mut index = 0;
        while index < bytes.len() {
            let byte = bytes[index];
            if Self::is_schema_delimiter(byte) || byte == b'#' {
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

            let (character, width) = Self::decode_utf8(bytes, index);
            if Self::is_whitespace_or_control(character) {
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

    const fn validate_newtype_name(name: &str) {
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

            if Self::is_schema_delimiter_other_than_colon(byte) || byte == b'#' {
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

            let (character, width) = Self::decode_utf8(bytes, index);
            if Self::is_whitespace_or_control(character) {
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

    const fn is_schema_delimiter_other_than_colon(byte: u8) -> bool {
        byte != b':' && Self::is_schema_delimiter(byte)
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
}
