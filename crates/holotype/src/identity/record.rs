#[derive(Debug, thiserror::Error)]
pub enum RecordIdErr {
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

    #[error(
        "record identifier could not be encoded within {} bytes",
        RecordIdentifier::MAX_ENCODED_LEN
    )]
    Encode,
}

const_format::impl_fmt! {
    impl RecordIdErr;

    pub const fn const_display_fmt(
        &self,
        formatter: &mut const_format::Formatter<'_>,
    ) -> Result<(), const_format::Error> {
        match self {
            Self::Empty => {
                formatter.write_str("record_id_str cannot be empty")
            }
            Self::MissingSeparator => const_format::writec!(
                formatter,
                "record_id_str is missing the '{}' separator between name and version",
                RecordIdentifier::SEPARATOR,
            ),
            Self::RecordName(error) => {
                match formatter.write_str("invalid record name: ") {
                    Ok(()) => error.const_display_fmt(formatter),
                    Err(format_error) => Err(format_error),
                }
            }
            Self::RecordVersion(error) => {
                match formatter.write_str("invalid record version: ") {
                    Ok(()) => error.const_display_fmt(formatter),
                    Err(format_error) => Err(format_error),
                }
            }
            Self::Encode => const_format::writec!(
                formatter,
                "record identifier could not be encoded within {} bytes",
                RecordIdentifier::MAX_ENCODED_LEN,
            ),
        }
    }
}

impl RecordIdErr {
    pub const fn message(&self) -> const_format::StrWriter<[u8; 128]> {
        let mut writer = const_format::StrWriter::new([0; 128]);

        {
            let writer_ref: &mut const_format::StrWriter = &mut writer;
            let mut formatter = writer_ref.make_formatter(const_format::FormattingFlags::NEW);

            const_format::unwrap!(self.const_display_fmt(&mut formatter));
        }

        writer
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RecordIdentifier<'a> {
    pub name: RecordName<'a>,
    pub version: RecordVersion,
    encoded: [u8; RecordIdentifier::MAX_ENCODED_LEN],
    encoded_len: core::num::NonZeroU8,
}

impl<'a> RecordIdentifier<'a> {
    const SEPARATOR: char = ':';
    const MAX_ENCODED_LEN: usize =
        RecordName::MAX_LEN + Self::SEPARATOR.len_utf8() + RecordVersion::MAX_ENCODED_LEN;

    pub const fn try_new(name: &'a str, version: u64) -> Self {
        let name = match RecordName::try_new(name) {
            Ok(name) => name,
            Err(error) => {
                let error = RecordIdErr::RecordName(error);
                let message = error.message();
                let message: &const_format::StrWriter = &message;

                const_panic::concat_panic!(message.as_str());
            }
        };

        let version = match RecordVersion::try_new(version) {
            Ok(version) => version,
            Err(error) => {
                let error = RecordIdErr::RecordVersion(error);
                let message = error.message();
                let message: &const_format::StrWriter = &message;

                const_panic::concat_panic!(message.as_str());
            }
        };

        match Self::try_from_validated(name, version) {
            Ok(identifier) => identifier,
            Err(error) => {
                let message = error.message();
                let message: &const_format::StrWriter = &message;

                const_panic::concat_panic!(message.as_str());
            }
        }
    }

    const fn try_from_validated(
        name: RecordName<'a>,
        version: RecordVersion,
    ) -> Result<Self, RecordIdErr> {
        let mut encoded = const_format::StrWriter::new([0; Self::MAX_ENCODED_LEN]);

        match const_format::writec!(
            encoded,
            "{}{}{}",
            name.encode(),
            Self::SEPARATOR,
            version.0.get(),
        ) {
            Ok(()) => {}
            Err(_) => return Err(RecordIdErr::Encode),
        }

        let Some(encoded_len) = core::num::NonZeroU8::new(encoded.len() as u8) else {
            return Err(RecordIdErr::Encode);
        };

        Ok(Self {
            name,
            version,
            encoded: *encoded.buffer(),
            encoded_len,
        })
    }

    pub const fn const_eq(&self, other: &Self) -> bool {
        self.version.0.get() == other.version.0.get()
            && const_format::utils::str_eq(self.name.value, other.name.value)
    }

    pub const fn encode(&self) -> &str {
        let (encoded, _) = self.encoded.split_at(self.encoded_len.get() as usize);

        match core::str::from_utf8(encoded) {
            Ok(id) => id,
            Err(_) => panic!("encoded record identifier is not valid UTF-8"),
        }
    }

    /// Decodes a record identifier from its `{name}:{version}` manifest.
    ///
    /// The resulting identifier borrows its name from `id_str`.
    pub fn decode(id_str: &'a str) -> Result<Self, RecordIdErr> {
        if id_str.is_empty() {
            return Err(RecordIdErr::Empty);
        }

        let Some((name, version)) = id_str.split_once(Self::SEPARATOR) else {
            return Err(RecordIdErr::MissingSeparator);
        };

        let name = RecordName::try_new(name)?;
        let version = RecordVersion::decode(version)?;

        Self::try_from_validated(name, version)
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

    #[error("name cannot contain '>', spaces or control characters")]
    ContainsReserved,

    #[error("name exceeds {} bytes (length: {len})", RecordName::MAX_LEN)]
    NameExceedsMaxLen { len: usize },
}

const_format::impl_fmt! {
    impl RecordNameErr;

    pub const fn const_display_fmt(
        &self,
        formatter: &mut const_format::Formatter<'_>,
    ) -> Result<(), const_format::Error> {
        match self {
            Self::Empty => formatter.write_str("name_str cannot be empty"),
            Self::ContainsSeparator => const_format::writec!(
                formatter,
                "name cannot contain the '{}' record identifier separator",
                RecordIdentifier::SEPARATOR,
            ),
            Self::ContainsReserved => {
                formatter.write_str("name cannot contain '>', spaces or control characters")
            }
            Self::NameExceedsMaxLen { len } => const_format::writec!(
                formatter,
                "name exceeds {} bytes (length: {})",
                RecordName::MAX_LEN,
                *len,
            ),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RecordName<'a> {
    value: &'a str,
}

impl<'a> RecordName<'a> {
    const MAX_LEN: usize = 64;

    const fn try_new(name_str: &'a str) -> Result<Self, RecordNameErr> {
        match Self::validate(name_str) {
            Ok(()) => Ok(Self { value: name_str }),
            Err(error) => Err(error),
        }
    }

    pub const fn len(&self) -> usize {
        self.value.len()
    }

    pub const fn encode(&self) -> &'a str {
        self.value
    }

    pub const fn validate(name_str: &str) -> Result<(), RecordNameErr> {
        let length = name_str.len();

        if length == 0 {
            return Err(RecordNameErr::Empty);
        }

        if length > Self::MAX_LEN {
            return Err(RecordNameErr::NameExceedsMaxLen { len: length });
        }

        let bytes = name_str.as_bytes();
        let mut index = 0;

        while index < bytes.len() {
            if bytes[index] == RecordIdentifier::SEPARATOR as u8 {
                return Err(RecordNameErr::ContainsSeparator);
            }

            // `>` closes the record id in a table name.
            if matches!(bytes[index], b'>' | b' ') || bytes[index].is_ascii_control() {
                return Err(RecordNameErr::ContainsReserved);
            }

            index += 1;
        }

        Ok(())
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

const_format::impl_fmt! {
    impl RecordVersionErr;

    pub const fn const_display_fmt(
        &self,
        formatter: &mut const_format::Formatter<'_>,
    ) -> Result<(), const_format::Error> {
        match self {
            Self::Empty => {
                formatter.write_str("version_str cannot be empty")
            }
            Self::NonNumeric => {
                formatter.write_str("version must contain only ASCII digits")
            }
            Self::ExceedsMaxValue => {
                formatter.write_str("version exceeds u64::MAX")
            }
            Self::Zero => {
                formatter.write_str("version must be greater than zero")
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RecordVersion(core::num::NonZeroU64);

impl RecordVersion {
    /// The number of decimal digits in `u64::MAX`.
    const MAX_ENCODED_LEN: usize = 20;

    const fn try_new(version: u64) -> Result<Self, RecordVersionErr> {
        let Some(version) = core::num::NonZeroU64::new(version) else {
            return Err(RecordVersionErr::Zero);
        };

        Ok(Self(version))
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
