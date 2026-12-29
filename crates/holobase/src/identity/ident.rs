#[derive(Debug)]
pub enum IdentErr {
    Empty,
    TooLong { max: usize, length: usize },
}

const_format::impl_fmt! {
    impl IdentErr;

    pub const fn const_display_fmt(
        &self,
        formatter: &mut const_format::Formatter<'_>,
    ) -> Result<(), const_format::Error> {
        match self {
            Self::Empty => formatter.write_str("identifier must not be empty"),
            Self::TooLong { max, length } => const_format::writec!(
                formatter,
                "identifier exceeds {} bytes (length: {})",
                *max,
                *length,
            ),
        }
    }
}

impl IdentErr {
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

impl core::fmt::Display for IdentErr {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let message = self.message();
        let message: &const_format::StrWriter = &message;

        formatter.write_str(message.as_str())
    }
}

impl core::error::Error for IdentErr {}

/// The name of a field, an enum variant or a database, with 1 to 128 bytes. The macros
/// take it from a Rust identifier.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct Ident<'a> {
    value: &'a str,
}

impl<'a> Ident<'a> {
    pub const MAX_LEN: usize = 128;

    pub const fn try_new(ident_str: &'a str) -> Result<Self, IdentErr> {
        let length = ident_str.len();

        if length == 0 {
            return Err(IdentErr::Empty);
        }

        if length > Self::MAX_LEN {
            return Err(IdentErr::TooLong {
                max: Self::MAX_LEN,
                length,
            });
        }

        Ok(Self { value: ident_str })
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

    /// Whether this name sorts before the other.
    pub const fn const_lt(&self, other: &Self) -> bool {
        let left = self.value.as_bytes();
        let right = other.value.as_bytes();

        let mut index = 0;
        while index < left.len() && index < right.len() {
            if left[index] != right[index] {
                return left[index] < right[index];
            }

            index += 1;
        }

        left.len() < right.len()
    }

    pub const fn encode(&self) -> &'a str {
        self.value
    }

    /// Rejects characters that a schema id uses as punctuation. A database name is in
    /// no schema id, so [`try_new`](Self::try_new) does not check this.
    pub const fn validate_schema_name(&self) {
        crate::schema::grammar::validate_schema_text(self.encode(), "schema field or variant name");
    }

    /// Reads a name that is given as a type, such as `TS!(email)`. A name that cannot
    /// be stored fails the build.
    pub const fn from_type_name<Name: tstr::IsTStr + ?Sized>() -> Ident<'static> {
        let ident = match Ident::try_new(Name::STR) {
            Ok(ident) => ident,
            Err(_) => {
                const_panic::concat_panic!("\ninvalid schema identifier", "\nname: ", Name::STR,)
            }
        };

        ident.validate_schema_name();
        ident
    }
}
