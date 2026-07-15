//! RedbDber - Shared schema
//! =========================
//!
//! Defines the persistent schema vocabulary and renderer shared by storage and
//! ordering projections. Each projection remains an independent schema value
//! owned by its domain-specific trait constant.

/// Persistent schema vocabulary shared by storage and ordering projections.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[doc(hidden)]
pub enum Schema {
    /// A nominal root wrapper.
    Newtype(&'static str, &'static Schema),
    /// A project-owned terminal token.
    Leaf(&'static str),
    /// A repeated child whose length is not part of the schema.
    Sequence(&'static Schema),
    /// An optional child.
    Optional(&'static Schema),
    /// A fixed-length repeated child.
    Array(u64, &'static Schema),
    /// Positional children in declaration order.
    Tuple(&'static [&'static Schema]),
    /// Reordered or projected positional children with source indices.
    IndexedTuple(&'static [SchemaIndex]),
    /// Named fields.
    Fields(&'static [SchemaEntry]),
    /// Named variants and their payloads.
    Variants(&'static [SchemaEntry]),
    /// A child compared in descending direction.
    Desc(&'static Schema),
}

/// One indexed positional schema member.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[doc(hidden)]
pub struct SchemaIndex {
    /// Original declaration position.
    pub index: usize,
    /// Schema of the child at that position.
    pub schema: &'static Schema,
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
    /// grammar reserves `!`, `~`, `(`, `)`, `?`, `;`, `,`, `:`, `<`,
    /// `>`, `[`, `]`, and `|`; ID envelopes additionally reserve `{` and `}`.
    pub fn render(&self) -> String {
        match self {
            Self::Newtype(name, inner) => format!("!{name}({})", inner.render()),
            Self::Leaf(token) => (*token).to_owned(),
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
            Self::IndexedTuple(entries) => {
                let inner = entries
                    .iter()
                    .map(|entry| format!("{}:{}", entry.index, entry.schema.render()))
                    .collect::<Vec<_>>()
                    .join(",");

                if entries.len() == 1 {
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
            Self::Desc(inner) => format!("~({})", inner.render()),
        }
    }
}
