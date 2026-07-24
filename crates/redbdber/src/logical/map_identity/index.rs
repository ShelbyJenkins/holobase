#[derive(Debug, thiserror::Error)]
pub enum IndexParseErr {
    #[error("index manifest contains an empty index")]
    EmptyIndexStr,

    #[error(
        "index manifest entry is missing its '{0}' separator",
        IndexRef::SEPARATOR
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
pub struct IndexRef<'a> {
    pub field: IndexField<'a>,
    pub kind: IndexKind,
}

impl<'a> IndexRef<'a> {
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

#[derive(Clone, Copy, Debug, Eq, PartialEq, PartialOrd, Ord)]
pub enum IndexKind {
    Set,
    Map,
}

impl IndexKind {
    fn decode(kind_str: &str) -> Result<Self, IndexParseErr> {
        match kind_str {
            super::SET_KEY => Ok(Self::Set),
            super::MAP_KEY => Ok(Self::Map),
            _ => Err(IndexParseErr::InvalidPhysicalTableKind),
        }
    }
}

impl core::fmt::Display for IndexKind {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Set => formatter.write_str(super::SET_KEY),
            Self::Map => formatter.write_str(super::MAP_KEY),
        }
    }
}

#[derive(Debug)]
pub enum IndexFieldErr {
    Empty,
    TooLong { max: usize, length: usize },
}

const_format::impl_fmt! {
    impl IndexFieldErr;

    pub const fn const_display_fmt(
        &self,
        formatter: &mut const_format::Formatter<'_>,
    ) -> Result<(), const_format::Error> {
        match self {
            Self::Empty => {
                formatter.write_str("index field must not be empty")
            }
            Self::TooLong { max, length } => const_format::writec!(
                formatter,
                "index field exceeds {} bytes (length: {})",
                *max,
                *length,
            ),
        }
    }
}

impl IndexFieldErr {
    const fn message(&self) -> const_format::StrWriter<[u8; 128]> {
        let mut writer = const_format::StrWriter::new([0; 128]);

        {
            let writer_ref: &mut const_format::StrWriter = &mut writer;
            let mut formatter = writer_ref.make_formatter(const_format::FormattingFlags::NEW);

            const_format::unwrap!(self.const_display_fmt(&mut formatter));
        }

        writer
    }
}

impl core::fmt::Display for IndexFieldErr {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let message = self.message();
        let message: &const_format::StrWriter = &message;
        formatter.write_str(message.as_str())
    }
}

impl core::error::Error for IndexFieldErr {}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct IndexField<'a>(pub &'a str);

impl<'a> IndexField<'a> {
    const MAX_LEN: usize = 128;

    fn decode(field_str: &'a str) -> Result<Self, IndexFieldErr> {
        Self::validate(field_str)?;
        Ok(Self(field_str))
    }

    const fn validate(field_str: &str) -> Result<(), IndexFieldErr> {
        match field_str.len() {
            0 => return Err(IndexFieldErr::Empty),
            len if len > Self::MAX_LEN => {
                return Err(IndexFieldErr::TooLong {
                    max: Self::MAX_LEN,
                    length: len,
                });
            }
            _ => {}
        }

        Ok(())
    }
}
