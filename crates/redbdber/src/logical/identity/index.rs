#[derive(Debug, thiserror::Error)]
pub enum IndexParseErr {
    #[error("index manifest contains an empty index")]
    EmptyIndexStr,

    #[error(
        "index manifest entry is missing its '{0}' separator",
        Index::SEPARATOR
    )]
    MissingIndexSep,

    #[error("invalid index field: {0}")]
    IndexField(#[from] IndexFieldErr),

    #[error(
        "invalid physical table kind: only '{0}' or '{1}' are valid record kinds",
        super::SET_KEY,
        super::MAP_KEY
    )]
    InvalidPhysicalTableKind,
}

#[derive(Debug, Eq, PartialEq)]
pub struct Index<'a> {
    pub field: IndexField<'a>,
    pub kind: IndexKind,
}

impl<'a> Index<'a> {
    const SEPARATOR: char = ':';

    pub fn decode(index_str: &'a str) -> Result<Self, IndexParseErr> {
        if index_str.is_empty() {
            return Err(IndexParseErr::EmptyIndexStr);
        }

        let Some((field, kind)) = index_str.split_once(Self::SEPARATOR) else {
            return Err(IndexParseErr::MissingIndexSep);
        };

        let field = IndexField::decode(field)?;
        let kind = IndexKind::decode(kind)?;

        Ok(Self { field, kind })
    }
}
