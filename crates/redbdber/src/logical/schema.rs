//! RedbDber - Logical schema
//! ==========================
//!
//! Defines the persistent logical schema vocabulary and renderer. A schema
//! records the complete stored shape plus occurrence metadata for payload
//! exclusion and non-default local comparison precedence.

/// Persistent logical type schema.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[doc(hidden)]
pub enum Schema {
    /// A nominal root wrapper.
    Newtype(&'static str, &'static Schema),
    /// A project-owned terminal token.
    Leaf(&'static str),
    /// An out-of-line boxed child.
    Boxed(&'static Schema),
    /// A repeated child whose length is not part of the schema.
    Sequence(&'static Schema),
    /// An optional child.
    Optional(&'static Schema),
    /// A fixed-length repeated child.
    Array(u64, &'static Schema),
    /// Positional children in declaration order.
    Tuple(&'static [&'static Schema]),
    /// Named fields.
    Fields(&'static [SchemaEntry]),
    /// Named variants and their payloads.
    Variants(&'static [SchemaEntry]),
    /// A stored child occurrence in a sibling group whose resolved comparison
    /// order differs from declaration order. The integer is its local rank.
    Order(u64, &'static Schema),
    /// A stored child occurrence excluded from comparison.
    Payload(&'static Schema),
}

/// One named field or variant schema member.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[doc(hidden)]
pub struct SchemaEntry {
    /// Persistent field or variant name.
    pub name: &'static str,
    /// Schema of the field or variant payload.
    pub schema: &'static Schema,
}

impl Schema {
    /// Renders this schema as the persistent payload for its owning ID.
    ///
    /// Every composite construct renders as one balanced delimited group.
    /// Terminals are non-empty and contain no grammar characters. The payload
    /// grammar reserves `!`, `(`, `)`, `?`, `;`, `,`, `:`, `<`, `>`, `[`,
    /// `]`, and `|`; the `box`, `order`, and `payload` tokens and ID envelopes
    /// are also reserved.
    pub fn render(&self) -> String {
        match self {
            Self::Newtype(name, inner) => format!("!{name}({})", inner.render()),
            Self::Leaf(token) => (*token).to_owned(),
            Self::Boxed(inner) => format!("box({})", inner.render()),
            Self::Sequence(inner) => format!("({})", inner.render()),
            Self::Optional(inner) => format!("?({})", inner.render()),
            Self::Array(length, inner) => format!("({};{})", inner.render(), length),
            Self::Tuple(elements) => {
                let inner = elements
                    .iter()
                    .map(|element| element.render())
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
                    .map(|entry| format!("({}:{})", entry.name, entry.schema.render()))
                    .collect::<Vec<_>>()
                    .join(",")
            ),
            Self::Variants(entries) => format!(
                "[{}]",
                entries
                    .iter()
                    .map(|entry| format!("{}:{}", entry.name, entry.schema.render()))
                    .collect::<Vec<_>>()
                    .join("|")
            ),
            Self::Order(position, inner) => {
                format!("order({position},{})", inner.render())
            }
            Self::Payload(inner) => format!("payload({})", inner.render()),
        }
    }
}
