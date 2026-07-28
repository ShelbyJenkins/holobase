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
            Self::Empty => formatter.write_str("field must not be empty"),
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
pub struct Field<'a> {
    value: &'a str,
}

impl<'a> Field<'a> {
    pub const MAX_LEN: usize = 128;

    pub const fn try_new(field_str: &'a str) -> Result<Self, FieldErr> {
        let length = field_str.len();

        if length == 0 {
            return Err(FieldErr::Empty);
        }

        if length > Self::MAX_LEN {
            return Err(FieldErr::TooLong {
                max: Self::MAX_LEN,
                length,
            });
        }

        Ok(Self { value: field_str })
    }

    pub const fn len(&self) -> usize {
        self.value.len()
    }

    pub const fn const_eq(&self, other: &Self) -> bool {
        let left = self.value.as_bytes();
        let right = other.value.as_bytes();

        if left.len() != right.len() {
            return false;
        }

        let mut index = 0;
        while index < left.len() {
            if left[index] != right[index] {
                return false;
            }

            index += 1;
        }

        true
    }

    pub const fn encode(&self) -> &'a str {
        self.value
    }

    pub const fn decode(field_str: &'a str) -> Result<Self, FieldErr> {
        Self::try_new(field_str)
    }
}
