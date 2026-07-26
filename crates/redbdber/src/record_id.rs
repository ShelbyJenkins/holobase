#[derive(Debug, thiserror::Error)]
pub enum RecordIdParseErr {
    #[error("record_id_str cannot be empty")]
    Empty,

    #[error("record_id_str is missing the ':' separator between name and version")]
    MissingSeparator,

    #[error("invalid record name: {0}")]
    RecordName(#[from] RecordNameErr),

    #[error("invalid record version: {0}")]
    RecordVersion(#[from] RecordVersionErr),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RecordIdentifier {
    pub name: RecordName,
    pub version: RecordVersion,
}

impl RecordIdentifier {
    /// Decodes a record identifier from it's manifest:
    /// '<{name}:{version}>'
    pub fn decode(id_str: &str) -> Result<Self, RecordIdParseErr> {
        if id_str.is_empty() {
            return Err(RecordIdParseErr::Empty);
        }
        let Some((name, version)) = id_str.split_once(':') else {
            return Err(RecordIdParseErr::MissingSeparator);
        };
        let name = RecordName::decode(name)?;
        let version = RecordVersion::decode(version)?;

        Ok(Self { name, version })
    }
}

#[derive(Debug, thiserror::Error)]
pub enum RecordNameErr {
    #[error("name_str cannot be empty")]
    Empty,

    #[error("name exceeds {} bytes (length: {len})", RecordName::MAX_LEN)]
    NameExceedsMaxLen { len: usize },
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RecordName(String);

impl RecordName {
    const MAX_LEN: usize = 64;

    fn decode(name_str: &str) -> Result<Self, RecordNameErr> {
        Self::validate(name_str)?;
        Ok(Self(name_str.to_owned()))
    }

    pub fn validate(name_str: &str) -> Result<(), RecordNameErr> {
        match name_str.len() {
            0 => return Err(RecordNameErr::Empty),
            len if len > Self::MAX_LEN => {
                return Err(RecordNameErr::NameExceedsMaxLen { len });
            }
            _ => Ok(()),
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum RecordVersionErr {
    #[error("version_str cannot be empty")]
    Empty,

    #[error("version must contain only ASCII digits")]
    NonNumeric,

    #[error("version exceeds u64::MAX")]
    ExceedsMaxValue,

    #[error("version must be greater than zero")]
    Zero,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RecordVersion(std::num::NonZeroU64);

impl RecordVersion {
    fn decode(version_str: &str) -> Result<Self, RecordVersionErr> {
        if version_str.is_empty() {
            return Err(RecordVersionErr::Empty);
        }

        if !version_str.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(RecordVersionErr::NonNumeric);
        }

        let version = version_str
            .parse::<u64>()
            .map_err(|_| RecordVersionErr::ExceedsMaxValue)?;

        std::num::NonZeroU64::new(version)
            .map(Self)
            .ok_or(RecordVersionErr::Zero)
    }

    pub fn validate(version_str: &str) -> Result<(), RecordVersionErr> {
        Self::decode(version_str).map(|_| ())
    }
}
