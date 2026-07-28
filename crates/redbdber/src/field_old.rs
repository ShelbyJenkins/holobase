use core::num::NonZeroU8;

#[derive(Debug)]
pub enum FieldErr {
    Empty,
    TooLong { max: usize, length: usize },
}

const_format::impl_fmt! {
    impl FieldErr;

    pub const fn const_display_fmt(
        &self,
        formatter: &mut const_format::Formatter<'_>,
    ) -> Result<(), const_format::Error> {
        match self {
            Self::Empty => {
                formatter.write_str("field must not be empty")
            }
            Self::TooLong { max, length } => const_format::writec!(
                formatter,
                "field exceeds {} bytes (length: {})",
                *max,
                *length,
            ),
        }
    }
}

impl FieldErr {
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

impl core::fmt::Display for FieldErr {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let message = self.message();
        let message: &const_format::StrWriter = &message;
        formatter.write_str(message.as_str())
    }
}

impl core::error::Error for FieldErr {}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct Field {
    bytes: [u8; Self::MAX_LEN],
    length: NonZeroU8,
}

impl Field {
    const MAX_LEN: usize = 128;

    pub const fn try_new(field_str: &str) -> Result<Self, FieldErr> {
        let field_len = field_str.len();
        if field_len > Self::MAX_LEN {
            return Err(FieldErr::TooLong {
                max: Self::MAX_LEN,
                length: field_len,
            });
        }

        let Some(length) = NonZeroU8::new(field_len as u8) else {
            return Err(FieldErr::Empty);
        };

        let mut bytes = [0; Self::MAX_LEN];
        let input = field_str.as_bytes();
        let mut index = 0;
        while index < field_len {
            bytes[index] = input[index];
            index += 1;
        }

        Ok(Self { bytes, length })
    }

    /// Compares two field names in a `const` context.
    ///
    /// `PartialEq` is not callable during const evaluation, and compile-time
    /// schema checks need to detect a repeated name before it reaches storage.
    pub const fn const_eq(&self, other: &Self) -> bool {
        if self.length.get() != other.length.get() {
            return false;
        }

        let length = self.length.get() as usize;
        let mut index = 0;
        while index < length {
            if self.bytes[index] != other.bytes[index] {
                return false;
            }
            index += 1;
        }

        true
    }

    pub const fn encode(&self) -> &str {
        let (bytes, _) = self.bytes.split_at(self.length.get() as usize);

        // SAFETY: construction copies bytes from a valid `str`, and callers
        // can access neither the bytes nor the length independently.
        unsafe { core::str::from_utf8_unchecked(bytes) }
    }

    pub fn decode(field_str: &str) -> Result<Self, FieldErr> {
        Self::try_new(field_str)
    }
}
