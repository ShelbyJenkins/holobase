#[derive(Debug, thiserror::Error)]
enum IndexesParseErr {
    #[error("index manifest is missing its '[' prefix")]
    MissingPrefix,

    #[error("index manifest is missing its ']' suffix")]
    MissingSuffix,

    #[error("index manifest contains an empty index")]
    EmptyIndexStr,

    #[error("index manifest entry is missing its ':' separator")]
    MissingIndexSep,

    #[error("invalid index field: {0}")]
    BadField(#[from] IndexFieldErr),

    #[error("index kind must be 'set' or 'map'")]
    BadKind,

    #[error("index fields must be sorted")]
    OutOfOrderIndex,

    #[error("index field is declared more than once")]
    DuplicateIndex,
}

#[derive(Debug, Eq, PartialEq)]
struct RecordIndexes<'a>(Option<Vec<(IndexField<'a>, IndexKind)>>);

impl<'a> RecordIndexes<'a> {
    /// Parses `[{field}:{set|map},...]`.
    fn decode(indexes_str: &'a str) -> Result<Self, IndexesParseErr> {
        let Some(indexes_str) = indexes_str.strip_prefix('[') else {
            return Err(IndexesParseErr::MissingPrefix);
        };

        let Some(indexes_str) = indexes_str.strip_suffix(']') else {
            return Err(IndexesParseErr::MissingSuffix);
        };

        if indexes_str.is_empty() {
            return Ok(Self(None));
        }

        let mut previous_field: Option<IndexField<'a>> = None;
        let mut indexes = Vec::new();

        for index_str in indexes_str.split(',') {
            if index_str.is_empty() {
                return Err(IndexesParseErr::EmptyIndexStr);
            }

            let Some((field, kind)) = index_str.split_once(':') else {
                return Err(IndexesParseErr::MissingIndexSep);
            };

            let field = IndexField::try_new(field)?;
            let kind = IndexKind::decode(kind)?;

            if let Some(previous_field) = previous_field {
                match previous_field.cmp(&field) {
                    core::cmp::Ordering::Less => {}
                    core::cmp::Ordering::Equal => {
                        return Err(IndexesParseErr::DuplicateIndex);
                    }
                    core::cmp::Ordering::Greater => {
                        return Err(IndexesParseErr::OutOfOrderIndex);
                    }
                }
            }

            previous_field = Some(field);
            indexes.push((field, kind));
        }

        debug_assert!(
            !indexes.is_empty(),
            "proves that a Some result is always non-empty"
        );

        Ok(Self(Some(indexes)))
    }
}

#[derive(Debug, Eq, PartialEq)]
enum IndexKind {
    Set,
    Map,
}

impl IndexKind {
    const SINGLE: &str = "set";
    const MULTIMAP: &str = "map";

    fn decode(kind_str: &str) -> Result<Self, IndexesParseErr> {
        match kind_str {
            Self::SINGLE => Ok(Self::Set),
            Self::MULTIMAP => Ok(Self::Map),
            _ => Err(IndexesParseErr::BadKind),
        }
    }
}

#[derive(Debug)]
enum IndexFieldErr {
    Empty,
    TooLong { max: usize, length: usize },
    InvalidFirstByte(u8),
    LoneUnderscore,
    InvalidByte(u8),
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
            Self::InvalidFirstByte(byte) => const_format::writec!(
                formatter,
                "index field has an invalid first byte (byte: {})",
                *byte,
            ),
            Self::LoneUnderscore => {
                formatter.write_str("index field must not be '_'")
            }
            Self::InvalidByte(byte) => const_format::writec!(
                formatter,
                "index field has an invalid byte (byte: {})",
                *byte,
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
struct IndexField<'a>(&'a str);

impl<'a> IndexField<'a> {
    const MAX_LEN: usize = 128;

    fn try_new(field_str: &'a str) -> Result<Self, IndexFieldErr> {
        Self::validate(field_str)?;
        Ok(Self(field_str))
    }

    const fn validate(field_str: &str) -> Result<(), IndexFieldErr> {
        let bytes = field_str.as_bytes();

        if bytes.is_empty() {
            return Err(IndexFieldErr::Empty);
        }

        if bytes.len() > Self::MAX_LEN {
            return Err(IndexFieldErr::TooLong {
                max: Self::MAX_LEN,
                length: bytes.len(),
            });
        }

        let first = bytes[0];

        if !first.is_ascii_alphabetic() && first != b'_' {
            return Err(IndexFieldErr::InvalidFirstByte(first));
        }

        if bytes.len() == 1 && first == b'_' {
            return Err(IndexFieldErr::LoneUnderscore);
        }

        let mut index = 1;

        while index < bytes.len() {
            let byte = bytes[index];

            if !byte.is_ascii_alphanumeric() && byte != b'_' {
                return Err(IndexFieldErr::InvalidByte(byte));
            }

            index += 1;
        }

        Ok(())
    }
}
