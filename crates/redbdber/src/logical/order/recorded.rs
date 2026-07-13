//! RedbDber - Recorded order
//! ==========================
//!
//! Defines the persistent ordering identity tree and validation errors produced
//! while recording ordering programs.

use core::fmt;

use super::probe::{FieldDecl, FieldKind};

const RESERVED: &[char] = &[
    '(', ')', '<', '>', '[', ']', ',', ':', ';', '?', '|', '!', '~', '{', '}',
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[doc(hidden)]
pub enum Declared {
    Leaf,
    Seq,
    Optional,
    Tuple(usize),
    Fields(&'static [&'static str]),
    Variants(&'static [DeclaredVariant]),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[doc(hidden)]
pub struct DeclaredVariant {
    pub name: &'static str,
    pub payload: DeclaredPayload,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[doc(hidden)]
pub enum DeclaredPayload {
    Unit,
    Tuple(usize),
    Fields(&'static [&'static str]),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrderError {
    context: Vec<String>,
    kind: OrderErrorKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum OrderErrorKind {
    InvalidName {
        kind: &'static str,
        name: String,
        character: Option<char>,
    },
    WrongSides,
    MismatchedFields {
        left: String,
        right: String,
    },
    MissingField {
        field: String,
    },
    UnknownField {
        field: String,
    },
    MissingVariant {
        variant: &'static str,
    },
    DuplicateVariant {
        variant: &'static str,
    },
    UnknownVariant {
        variant: &'static str,
    },
    WrongShape {
        expected: &'static str,
        found: &'static str,
    },
}

impl OrderError {
    pub(crate) fn invalid_name(kind: &'static str, name: &str) -> Self {
        let character = name.chars().find(|character| RESERVED.contains(character));
        Self {
            context: Vec::new(),
            kind: OrderErrorKind::InvalidName {
                kind,
                name: name.to_owned(),
                character,
            },
        }
    }

    pub(crate) fn wrong_sides() -> Self {
        Self {
            context: Vec::new(),
            kind: OrderErrorKind::WrongSides,
        }
    }

    pub(crate) fn mismatched_fields(left: FieldDecl, right: FieldDecl) -> Self {
        Self {
            context: Vec::new(),
            kind: OrderErrorKind::MismatchedFields {
                left: left.label(),
                right: right.label(),
            },
        }
    }

    fn missing_field(field: String) -> Self {
        Self {
            context: Vec::new(),
            kind: OrderErrorKind::MissingField { field },
        }
    }

    fn unknown_field(field: String) -> Self {
        Self {
            context: Vec::new(),
            kind: OrderErrorKind::UnknownField { field },
        }
    }

    pub(crate) fn missing_variant(variant: &'static str) -> Self {
        Self {
            context: Vec::new(),
            kind: OrderErrorKind::MissingVariant { variant },
        }
    }

    pub(crate) fn duplicate_variant(variant: &'static str) -> Self {
        Self {
            context: Vec::new(),
            kind: OrderErrorKind::DuplicateVariant { variant },
        }
    }

    pub(crate) fn unknown_variant(variant: &'static str) -> Self {
        Self {
            context: Vec::new(),
            kind: OrderErrorKind::UnknownVariant { variant },
        }
    }

    pub(crate) fn wrong_shape(expected: &'static str, found: &'static str) -> Self {
        Self {
            context: Vec::new(),
            kind: OrderErrorKind::WrongShape { expected, found },
        }
    }

    pub(crate) fn at(mut self, context: impl Into<String>) -> Self {
        self.context.insert(0, context.into());
        self
    }
}

impl fmt::Display for OrderError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if !self.context.is_empty() {
            write!(
                formatter,
                "invalid ordering at {}: ",
                self.context.join(" -> ")
            )?;
        } else {
            formatter.write_str("invalid ordering: ")?;
        }

        match &self.kind {
            OrderErrorKind::InvalidName {
                kind,
                name,
                character,
            } => match character {
                Some(character) => write!(
                    formatter,
                    "{kind} `{name}` contains reserved grammar character `{character}`"
                ),
                None => write!(formatter, "{kind} must not be empty"),
            },
            OrderErrorKind::WrongSides => formatter.write_str(
                "comparisons must use the left probe as the receiver and the right probe as the argument; use `reverse()` for descending order",
            ),
            OrderErrorKind::MismatchedFields { left, right } => write!(
                formatter,
                "cannot compare {left} with {right}; both operands must name the same declared field"
            ),
            OrderErrorKind::MissingField { field } => write!(
                formatter,
                "field {field} is never compared; keys differing only in that field would compare equal"
            ),
            OrderErrorKind::UnknownField { field } => {
                write!(formatter, "comparison references undeclared field {field}")
            }
            OrderErrorKind::MissingVariant { variant } => write!(
                formatter,
                "variant `{variant}` has no ordering arm"
            ),
            OrderErrorKind::DuplicateVariant { variant } => write!(
                formatter,
                "variant `{variant}` has more than one ordering arm"
            ),
            OrderErrorKind::UnknownVariant { variant } => write!(
                formatter,
                "ordering arm names undeclared variant `{variant}`"
            ),
            OrderErrorKind::WrongShape { expected, found } => write!(
                formatter,
                "comparison program produced {found}, but the declared key shape is {expected}"
            ),
        }
    }
}

impl std::error::Error for OrderError {}

#[derive(Debug, Clone, PartialEq, Eq)]
#[doc(hidden)]
pub struct RecordedOrder {
    node: Node,
}

impl RecordedOrder {
    pub(crate) fn new(node: Node) -> Self {
        Self { node }
    }

    pub(crate) fn into_node(self) -> Node {
        self.node
    }

    pub fn render(&self) -> String {
        self.node.render()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[doc(hidden)]
pub enum Node {
    Empty,
    Leaf(&'static str),
    Seq(Box<Node>),
    Optional(Box<Node>),
    Tuple(Vec<TupleEntry>),
    Fields(Vec<FieldEntry>),
    Variants(Vec<VariantEntry>),
    Rev(Box<Node>),
    Named(&'static str),
    Chain(Vec<Node>),
    Field { field: FieldDecl, order: Box<Node> },
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[doc(hidden)]
pub struct TupleEntry {
    pub index: Option<usize>,
    pub order: Node,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[doc(hidden)]
pub struct FieldEntry {
    pub name: &'static str,
    pub order: Node,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[doc(hidden)]
pub struct VariantEntry {
    pub name: &'static str,
    pub order: Node,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RecordedArm {
    pub name: &'static str,
    pub order: Node,
}

impl Node {
    pub(crate) fn field(field: FieldDecl, order: Node) -> Self {
        Self::Field {
            field,
            order: Box::new(order),
        }
    }

    pub(crate) fn append(left: Self, right: Self) -> Self {
        let mut nodes = Vec::new();
        Self::append_into(left, &mut nodes);
        Self::append_into(right, &mut nodes);

        match nodes.len() {
            0 => Self::Empty,
            1 => nodes.pop().expect("one node was recorded"),
            _ => Self::Chain(nodes),
        }
    }

    fn append_into(node: Self, nodes: &mut Vec<Self>) {
        match node {
            Self::Empty => {}
            Self::Chain(inner) => {
                for node in inner {
                    Self::append_into(node, nodes);
                }
            }
            node => nodes.push(node),
        }
    }

    pub(crate) fn reversed(self) -> Self {
        match self {
            Self::Empty => Self::Empty,
            Self::Rev(inner) => *inner,
            Self::Chain(nodes) => Self::Chain(nodes.into_iter().map(Self::reversed).collect()),
            Self::Field { field, order } => Self::Field {
                field,
                order: Box::new(order.reversed()),
            },
            node => Self::Rev(Box::new(node)),
        }
    }

    pub(crate) fn normalize_for(self, declared: Declared) -> Result<Self, OrderError> {
        match declared {
            Declared::Leaf => self.normalize_terminal("a leaf"),
            Declared::Seq => {
                self.normalize_wrapped_shape("a sequence", |node| matches!(node, Self::Seq(_)))
            }
            Declared::Optional => self
                .normalize_wrapped_shape("an optional", |node| matches!(node, Self::Optional(_))),
            Declared::Tuple(length) => self.normalize_tuple(length),
            Declared::Fields(fields) => self.normalize_fields(fields),
            Declared::Variants(variants) => self.normalize_variants(variants),
        }
    }

    fn normalize_terminal(self, expected: &'static str) -> Result<Self, OrderError> {
        self.normalize_wrapped_shape(expected, |node| {
            matches!(node, Self::Leaf(_) | Self::Named(_))
        })
    }

    fn normalize_wrapped_shape(
        self,
        expected: &'static str,
        matches: impl Fn(&Self) -> bool,
    ) -> Result<Self, OrderError> {
        let node = self.normalize_general()?;
        let base = match &node {
            Self::Rev(inner) => inner.as_ref(),
            node => node,
        };

        if matches(base) {
            Ok(node)
        } else {
            Err(OrderError::wrong_shape(expected, node.kind()))
        }
    }

    fn normalize_general(self) -> Result<Self, OrderError> {
        match self {
            Self::Empty => Ok(Self::Empty),
            Self::Leaf(token) => {
                validate_name("leaf token", token)?;
                Ok(Self::Leaf(token))
            }
            Self::Seq(inner) => Ok(Self::Seq(Box::new(inner.normalize_general()?))),
            Self::Optional(inner) => Ok(Self::Optional(Box::new(inner.normalize_general()?))),
            Self::Tuple(entries) => {
                let entries = entries
                    .into_iter()
                    .map(|entry| {
                        Ok(TupleEntry {
                            index: entry.index,
                            order: entry.order.normalize_general()?,
                        })
                    })
                    .collect::<Result<Vec<_>, OrderError>>()?;
                Ok(Self::Tuple(entries))
            }
            Self::Fields(entries) => {
                let entries = entries
                    .into_iter()
                    .map(|entry| {
                        validate_name("field name", entry.name)?;
                        Ok(FieldEntry {
                            name: entry.name,
                            order: entry.order.normalize_general()?,
                        })
                    })
                    .collect::<Result<Vec<_>, OrderError>>()?;
                Ok(Self::Fields(entries))
            }
            Self::Variants(entries) => {
                let entries = entries
                    .into_iter()
                    .map(|entry| {
                        validate_name("variant name", entry.name)?;
                        Ok(VariantEntry {
                            name: entry.name,
                            order: entry.order.normalize_general()?,
                        })
                    })
                    .collect::<Result<Vec<_>, OrderError>>()?;
                Ok(Self::Variants(entries))
            }
            Self::Rev(inner) => match inner.normalize_general()? {
                Self::Empty => Ok(Self::Empty),
                Self::Rev(inner) => Ok(*inner),
                node => Ok(Self::Rev(Box::new(node))),
            },
            Self::Named(name) => {
                validate_name("comparator name", name)?;
                Ok(Self::Named(name))
            }
            Self::Chain(nodes) => {
                let mut normalized = Vec::new();
                for node in nodes {
                    Self::append_into(node.normalize_general()?, &mut normalized);
                }
                match normalized.len() {
                    0 => Ok(Self::Empty),
                    1 => Ok(normalized.pop().expect("one node was normalized")),
                    _ => Ok(Self::Chain(normalized)),
                }
            }
            Self::Field { field, order } => Ok(Self::Field {
                field,
                order: Box::new(order.normalize_general()?),
            }),
        }
    }

    fn normalize_fields(self, declared: &'static [&'static str]) -> Result<Self, OrderError> {
        for name in declared {
            validate_name("field name", name)?;
        }

        let comparisons = self.comparisons()?;
        let mut covered = vec![false; declared.len()];
        let mut entries = Vec::with_capacity(comparisons.len());

        for comparison in comparisons {
            let (field, order) = match comparison {
                Self::Field { field, order } => (field, order),
                node => return Err(OrderError::wrong_shape("a named-field chain", node.kind())),
            };

            let FieldKind::Named(name) = field.kind else {
                return Err(OrderError::wrong_shape(
                    "a named-field chain",
                    "a positional-field comparison",
                ));
            };

            if field.index >= declared.len() || declared[field.index] != name {
                return Err(OrderError::unknown_field(format!("`{name}`")));
            }

            covered[field.index] = true;
            entries.push(FieldEntry {
                name,
                order: order
                    .normalize_general()
                    .map_err(|error| error.at(format!("field `{name}`")))?,
            });
        }

        for (index, name) in declared.iter().enumerate() {
            if !covered[index] {
                return Err(OrderError::missing_field(format!("`{name}`")));
            }
        }

        Ok(Self::Fields(entries))
    }

    fn normalize_tuple(self, length: usize) -> Result<Self, OrderError> {
        let comparisons = self.comparisons()?;
        let mut covered = vec![false; length];
        let mut entries = Vec::with_capacity(comparisons.len());
        let mut indices = Vec::with_capacity(comparisons.len());

        for comparison in comparisons {
            let (field, order) = match comparison {
                Self::Field { field, order } => (field, order),
                node => {
                    return Err(OrderError::wrong_shape(
                        "a positional-field chain",
                        node.kind(),
                    ));
                }
            };

            let FieldKind::Positional(index) = field.kind else {
                return Err(OrderError::wrong_shape(
                    "a positional-field chain",
                    "a named-field comparison",
                ));
            };

            if index >= length || field.index != index {
                return Err(OrderError::unknown_field(format!("#{index}")));
            }

            covered[index] = true;
            indices.push(index);
            entries.push(TupleEntry {
                index: None,
                order: order
                    .normalize_general()
                    .map_err(|error| error.at(format!("field #{index}")))?,
            });
        }

        for (index, is_covered) in covered.into_iter().enumerate() {
            if !is_covered {
                return Err(OrderError::missing_field(format!("#{index}")));
            }
        }

        let declaration_order = indices.len() == length
            && indices
                .iter()
                .enumerate()
                .all(|(position, index)| position == *index);

        if !declaration_order {
            for (entry, index) in entries.iter_mut().zip(indices) {
                entry.index = Some(index);
            }
        }

        Ok(Self::Tuple(entries))
    }

    fn normalize_variants(self, declared: &'static [DeclaredVariant]) -> Result<Self, OrderError> {
        match self.normalize_general()? {
            Self::Variants(entries) => {
                validate_variant_set(declared, &entries)?;
                Ok(Self::Variants(entries))
            }
            Self::Rev(inner) => match *inner {
                Self::Variants(entries) => {
                    validate_variant_set(declared, &entries)?;
                    Ok(Self::Rev(Box::new(Self::Variants(entries))))
                }
                node => Err(OrderError::wrong_shape("an enum", node.kind())),
            },
            node => Err(OrderError::wrong_shape("an enum", node.kind())),
        }
    }

    fn comparisons(self) -> Result<Vec<Self>, OrderError> {
        match self.normalize_general()? {
            Self::Empty => Ok(Vec::new()),
            Self::Chain(nodes) => Ok(nodes),
            node => Ok(vec![node]),
        }
    }

    fn kind(&self) -> &'static str {
        match self {
            Self::Empty => "an empty comparison",
            Self::Leaf(_) => "a leaf",
            Self::Seq(_) => "a sequence",
            Self::Optional(_) => "an optional",
            Self::Tuple(_) => "a tuple",
            Self::Fields(_) => "a named-field structure",
            Self::Variants(_) => "an enum",
            Self::Rev(_) => "a reversed comparison",
            Self::Named(_) => "a named comparator",
            Self::Chain(_) => "a comparison chain",
            Self::Field { .. } => "a field comparison",
        }
    }

    fn render(&self) -> String {
        match self {
            Self::Empty => String::new(),
            Self::Leaf(token) => (*token).to_owned(),
            Self::Seq(inner) => format!("({})", inner.render()),
            Self::Optional(inner) => format!("?({})", inner.render()),
            Self::Tuple(entries) => {
                let inner = entries
                    .iter()
                    .map(|entry| match entry.index {
                        Some(index) => format!("{index}:{}", entry.order.render()),
                        None => entry.order.render(),
                    })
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
                    .map(|entry| format!("({}:{})", entry.name, entry.order.render()))
                    .collect::<Vec<_>>()
                    .join(",")
            ),
            Self::Variants(entries) => format!(
                "[{}]",
                entries
                    .iter()
                    .map(|entry| format!("{}:{}", entry.name, entry.order.render()))
                    .collect::<Vec<_>>()
                    .join("|")
            ),
            Self::Rev(inner) => format!("~({})", inner.render()),
            Self::Named(name) => format!("!{name}"),
            Self::Chain(_) | Self::Field { .. } => {
                panic!("recorded order was rendered before normalization")
            }
        }
    }
}

pub(crate) fn finish_variants(
    declared: &'static [DeclaredVariant],
    arms: Vec<RecordedArm>,
) -> Result<Node, OrderError> {
    let entries = arms
        .into_iter()
        .map(|arm| {
            let declaration = declared
                .iter()
                .find(|variant| variant.name == arm.name)
                .ok_or_else(|| OrderError::unknown_variant(arm.name))?;

            let order = (|| match declaration.payload {
                DeclaredPayload::Unit => match arm.order.normalize_general()? {
                    Node::Empty => Ok(Node::Leaf("unit")),
                    node => Err(OrderError::wrong_shape(
                        "a unit variant payload",
                        node.kind(),
                    )),
                },
                DeclaredPayload::Tuple(length) => arm.order.normalize_tuple(length),
                DeclaredPayload::Fields(fields) => arm.order.normalize_fields(fields),
            })()
            .map_err(|error| error.at(format!("variant `{}`", arm.name)))?;

            Ok(VariantEntry {
                name: arm.name,
                order,
            })
        })
        .collect::<Result<Vec<_>, OrderError>>()?;

    validate_variant_set(declared, &entries)?;
    Ok(Node::Variants(entries))
}

fn validate_variant_set(
    declared: &'static [DeclaredVariant],
    entries: &[VariantEntry],
) -> Result<(), OrderError> {
    for variant in declared {
        validate_name("variant name", variant.name)?;
    }

    for entry in entries {
        if !declared.iter().any(|variant| variant.name == entry.name) {
            return Err(OrderError::unknown_variant(entry.name));
        }

        if entries
            .iter()
            .filter(|other| other.name == entry.name)
            .count()
            > 1
        {
            return Err(OrderError::duplicate_variant(entry.name));
        }
    }

    for variant in declared {
        if !entries.iter().any(|entry| entry.name == variant.name) {
            return Err(OrderError::missing_variant(variant.name));
        }
    }

    Ok(())
}

fn validate_name(kind: &'static str, name: &str) -> Result<(), OrderError> {
    if name.is_empty() || name.chars().any(|character| RESERVED.contains(&character)) {
        Err(OrderError::invalid_name(kind, name))
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_the_persistent_grammar() {
        assert_eq!(RecordedOrder::new(Node::Leaf("u8")).render(), "u8");
        assert_eq!(
            RecordedOrder::new(Node::Seq(Box::new(Node::Leaf("str")))).render(),
            "(str)"
        );
        assert_eq!(
            RecordedOrder::new(Node::Optional(Box::new(Node::Leaf("u64")))).render(),
            "?(u64)"
        );
        assert_eq!(
            RecordedOrder::new(Node::Tuple(vec![TupleEntry {
                index: None,
                order: Node::Leaf("u8"),
            }]))
            .render(),
            "(u8,)"
        );
        assert_eq!(RecordedOrder::new(Node::Tuple(Vec::new())).render(), "()");
        assert_eq!(RecordedOrder::new(Node::Fields(Vec::new())).render(), "<>");
        assert_eq!(
            RecordedOrder::new(Node::Variants(Vec::new())).render(),
            "[]"
        );
        assert_eq!(RecordedOrder::new(Node::Leaf("unit")).render(), "unit");
        assert_eq!(
            RecordedOrder::new(Node::Fields(vec![
                FieldEntry {
                    name: "a",
                    order: Node::Leaf("u8"),
                },
                FieldEntry {
                    name: "b",
                    order: Node::Leaf("str"),
                },
            ]))
            .render(),
            "<(a:u8),(b:str)>"
        );
        assert_eq!(
            RecordedOrder::new(Node::Rev(Box::new(Node::Leaf("str")))).render(),
            "~(str)"
        );
        assert_eq!(
            RecordedOrder::new(Node::Named("length-first-v1")).render(),
            "!length-first-v1"
        );
    }

    #[test]
    fn legacy_distinctness_set_remains_distinct() {
        let empty_fields = RecordedOrder::new(Node::Fields(Vec::new())).render();
        let unit = RecordedOrder::new(Node::Leaf("unit")).render();
        let empty_tuple = RecordedOrder::new(Node::Tuple(Vec::new())).render();
        let empty_variants = RecordedOrder::new(Node::Variants(Vec::new())).render();

        assert_eq!(empty_fields, "<>");
        assert_eq!(unit, "unit");
        assert_eq!(empty_tuple, "()");
        assert_eq!(empty_variants, "[]");
        assert_ne!(empty_fields, unit);
        assert_ne!(empty_fields, empty_tuple);
        assert_ne!(empty_fields, empty_variants);
        assert_ne!(unit, empty_tuple);
        assert_ne!(unit, empty_variants);
        assert_ne!(empty_tuple, empty_variants);
    }

    #[test]
    fn positional_normalization_indexes_only_non_declaration_order_programs() {
        let declaration_order = Node::append(
            Node::field(FieldDecl::positional(0), Node::Leaf("u64")),
            Node::field(FieldDecl::positional(1), Node::Leaf("str")),
        )
        .normalize_for(Declared::Tuple(2))
        .expect("declaration-order tuple should normalize");

        assert_eq!(RecordedOrder::new(declaration_order).render(), "(u64,str)");

        let permuted = Node::append(
            Node::field(FieldDecl::positional(1), Node::Leaf("u64")),
            Node::field(
                FieldDecl::positional(0),
                Node::Rev(Box::new(Node::Leaf("str"))),
            ),
        )
        .normalize_for(Declared::Tuple(2))
        .expect("permuted tuple should normalize");

        assert_eq!(RecordedOrder::new(permuted).render(), "(1:u64,0:~(str))");

        let one_tuple = Node::field(FieldDecl::positional(0), Node::Leaf("u8"))
            .normalize_for(Declared::Tuple(1))
            .expect("one-tuple should normalize");
        let sequence = Node::Seq(Box::new(Node::Leaf("u8")))
            .normalize_for(Declared::Seq)
            .expect("sequence should normalize");

        assert_eq!(RecordedOrder::new(one_tuple).render(), "(u8,)");
        assert_eq!(RecordedOrder::new(sequence).render(), "(u8)");
    }

    #[test]
    fn named_fields_normalize_in_program_order() {
        let node = Node::append(
            Node::field(FieldDecl::named(1, "b"), Node::Leaf("str")),
            Node::field(FieldDecl::named(0, "a"), Node::Leaf("u8")),
        )
        .normalize_for(Declared::Fields(&["a", "b"]))
        .expect("named fields should normalize");

        assert_eq!(RecordedOrder::new(node).render(), "<(b:str),(a:u8)>");
    }

    #[test]
    fn variants_validate_totality_and_preserve_arm_rank() {
        const VARIANTS: &[DeclaredVariant] = &[
            DeclaredVariant {
                name: "A",
                payload: DeclaredPayload::Unit,
            },
            DeclaredVariant {
                name: "B",
                payload: DeclaredPayload::Tuple(1),
            },
        ];

        let node = finish_variants(
            VARIANTS,
            vec![
                RecordedArm {
                    name: "B",
                    order: Node::field(FieldDecl::positional(0), Node::Leaf("u64")),
                },
                RecordedArm {
                    name: "A",
                    order: Node::Empty,
                },
            ],
        )
        .expect("complete variant arms should normalize");

        assert_eq!(RecordedOrder::new(node).render(), "[B:(u64,)|A:unit]");

        let missing = finish_variants(
            VARIANTS,
            vec![RecordedArm {
                name: "A",
                order: Node::Empty,
            }],
        )
        .expect_err("a missing variant must fail");
        assert!(missing.to_string().contains("`B`"));

        let duplicate = finish_variants(
            VARIANTS,
            vec![
                RecordedArm {
                    name: "A",
                    order: Node::Empty,
                },
                RecordedArm {
                    name: "A",
                    order: Node::Empty,
                },
                RecordedArm {
                    name: "B",
                    order: Node::field(FieldDecl::positional(0), Node::Leaf("u64")),
                },
            ],
        )
        .expect_err("a duplicate variant must fail");
        assert!(duplicate.to_string().contains("`A`"));
    }

    #[test]
    fn nested_composites_keep_the_legacy_grouping() {
        let node = Node::Tuple(vec![
            TupleEntry {
                index: None,
                order: Node::Fields(vec![FieldEntry {
                    name: "a",
                    order: Node::Leaf("u8"),
                }]),
            },
            TupleEntry {
                index: None,
                order: Node::Optional(Box::new(Node::Fields(vec![FieldEntry {
                    name: "b",
                    order: Node::Leaf("u16"),
                }]))),
            },
            TupleEntry {
                index: None,
                order: Node::Seq(Box::new(Node::Fields(vec![FieldEntry {
                    name: "c",
                    order: Node::Leaf("str"),
                }]))),
            },
            TupleEntry {
                index: None,
                order: Node::Variants(vec![VariantEntry {
                    name: "V",
                    order: Node::Fields(vec![FieldEntry {
                        name: "d",
                        order: Node::Leaf("bool"),
                    }]),
                }]),
            },
        ])
        .normalize_general()
        .expect("nested composites should normalize");

        assert_eq!(
            RecordedOrder::new(node).render(),
            "(<(a:u8)>,?(<(b:u16)>),(<(c:str)>),[V:<(d:bool)>])"
        );
    }

    #[test]
    fn field_coverage_and_grammar_names_are_validated() {
        let missing = Node::field(FieldDecl::named(0, "a"), Node::Leaf("u8"))
            .normalize_for(Declared::Fields(&["a", "b"]))
            .expect_err("an uncovered field must fail");
        assert!(missing.to_string().contains("`b`"));

        let invalid_field = Node::field(FieldDecl::named(0, "bad:name"), Node::Leaf("u8"))
            .normalize_for(Declared::Fields(&["bad:name"]))
            .expect_err("reserved field-name characters must fail");
        assert!(
            invalid_field
                .to_string()
                .contains("reserved grammar character")
        );

        let invalid_variant = validate_variant_set(
            &[DeclaredVariant {
                name: "bad|variant",
                payload: DeclaredPayload::Unit,
            }],
            &[VariantEntry {
                name: "bad|variant",
                order: Node::Leaf("unit"),
            }],
        )
        .expect_err("reserved variant-name characters must fail");
        assert!(
            invalid_variant
                .to_string()
                .contains("reserved grammar character")
        );

        let invalid_comparator = Node::Named("bad:name")
            .normalize_for(Declared::Leaf)
            .expect_err("reserved comparator-name characters must fail");
        assert!(
            invalid_comparator
                .to_string()
                .contains("reserved grammar character")
        );
    }
}
