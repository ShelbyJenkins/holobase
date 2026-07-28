use core::num::{NonZeroU8, NonZeroU64};

#[derive(Debug, thiserror::Error)]
pub enum RecordIdParseErr {
    #[error("record_id_str cannot be empty")]
    Empty,

    #[error(
        "record_id_str is missing the '{}' separator between name and version",
        RecordIdentifier::SEPARATOR
    )]
    MissingSeparator,

    #[error("invalid record name: {0}")]
    RecordName(#[from] RecordNameErr),

    #[error("invalid record version: {0}")]
    RecordVersion(#[from] RecordVersionErr),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RecordIdentifier {
    pub name: RecordName,
    pub version: RecordVersion,
}

impl RecordIdentifier {
    const SEPARATOR: char = ':';

    pub const fn try_new(name: &str, version: u64) -> Result<Self, RecordIdParseErr> {
        let name = match RecordName::try_new(name) {
            Ok(name) => name,
            Err(error) => return Err(RecordIdParseErr::RecordName(error)),
        };
        let version = match RecordVersion::try_new(version) {
            Ok(version) => version,
            Err(error) => return Err(RecordIdParseErr::RecordVersion(error)),
        };

        Ok(Self { name, version })
    }

    pub fn encode(&self) -> String {
        format!(
            "{}{}{}",
            self.name.encode(),
            Self::SEPARATOR,
            self.version.encode()
        )
    }

    /// Decodes a record identifier from it's manifest:
    /// '<{name}:{version}>'
    pub fn decode(id_str: &str) -> Result<Self, RecordIdParseErr> {
        if id_str.is_empty() {
            return Err(RecordIdParseErr::Empty);
        }
        let Some((name, version)) = id_str.split_once(Self::SEPARATOR) else {
            return Err(RecordIdParseErr::MissingSeparator);
        };
        let name = RecordName::try_new(name)?;
        let version = RecordVersion::decode(version)?;

        Ok(Self { name, version })
    }
}

#[derive(Debug, thiserror::Error)]
pub enum RecordNameErr {
    #[error("name_str cannot be empty")]
    Empty,

    #[error(
        "name cannot contain the '{}' record identifier separator",
        RecordIdentifier::SEPARATOR
    )]
    ContainsSeparator,

    #[error("name exceeds {} bytes (length: {len})", RecordName::MAX_LEN)]
    NameExceedsMaxLen { len: usize },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RecordName {
    bytes: [u8; Self::MAX_LEN],
    length: NonZeroU8,
}

impl RecordName {
    const MAX_LEN: usize = 64;

    const fn try_new(name_str: &str) -> Result<Self, RecordNameErr> {
        let length = match Self::validated_length(name_str) {
            Ok(length) => length,
            Err(error) => return Err(error),
        };

        let mut bytes = [0; Self::MAX_LEN];
        let input = name_str.as_bytes();
        let mut index = 0;
        while index < input.len() {
            bytes[index] = input[index];
            index += 1;
        }

        Ok(Self { bytes, length })
    }

    const fn encode(&self) -> &str {
        let (bytes, _) = self.bytes.split_at(self.length.get() as usize);

        // SAFETY: construction copies bytes from a valid `str`, and callers
        // can access neither the bytes nor the length independently.
        unsafe { core::str::from_utf8_unchecked(bytes) }
    }

    pub const fn validate(name_str: &str) -> Result<(), RecordNameErr> {
        match Self::validated_length(name_str) {
            Ok(_) => Ok(()),
            Err(error) => Err(error),
        }
    }

    const fn validated_length(name_str: &str) -> Result<NonZeroU8, RecordNameErr> {
        let length = name_str.len();
        if length > Self::MAX_LEN {
            return Err(RecordNameErr::NameExceedsMaxLen { len: length });
        }

        let Some(length) = NonZeroU8::new(length as u8) else {
            return Err(RecordNameErr::Empty);
        };

        let bytes = name_str.as_bytes();
        let mut index = 0;
        while index < bytes.len() {
            if bytes[index] == b':' {
                return Err(RecordNameErr::ContainsSeparator);
            }
            index += 1;
        }

        Ok(length)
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RecordVersion(NonZeroU64);

impl RecordVersion {
    const fn try_new(version: u64) -> Result<Self, RecordVersionErr> {
        let Some(version) = NonZeroU64::new(version) else {
            return Err(RecordVersionErr::Zero);
        };

        Ok(Self(version))
    }

    fn encode(&self) -> String {
        self.0.to_string()
    }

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

        Self::try_new(version)
    }

    pub fn validate(version_str: &str) -> Result<(), RecordVersionErr> {
        Self::decode(version_str).map(|_| ())
    }
}
