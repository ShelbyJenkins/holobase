const VERSION_SEPARATOR: &str = ":v";
const INDEX_NAMESPACE: &str = ":index:";
const INDEX_TYPE_SEPARATOR: &str = ":";
const SINGLE_INDEX_TYPE: &str = "single";
const MULTIMAP_INDEX_TYPE: &str = "multimap";

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct RecordMapIdentity(MapIdentity);

impl RecordMapIdentity {
    /// Creates the identity for a persistent record map.
    ///
    /// Names must be non-empty ASCII names no longer than 64 bytes. The
    /// first and last bytes must be an ASCII letter, digit, or underscore.
    /// Interior bytes may additionally be `-` or `.`. Versions begin at one.
    #[track_caller]
    pub const fn new(name: &str, version: u64) -> Self {
        let name_bytes = name.as_bytes();

        if name_bytes.is_empty() {
            ::const_panic::concat_panic!("\nrecord map name must not be empty");
        }
        if name_bytes.len() > MapIdentity::MAX_RECORD_NAME_LEN {
            ::const_panic::concat_panic!(
                "\nrecord map name exceeds RedbDber's maximum length",
                "\nname: ",
                name,
                "\nlength: ",
                name_bytes.len(),
                "\nmaximum length: ",
                MapIdentity::MAX_RECORD_NAME_LEN,
            );
        }

        let first = name_bytes[0];
        let first_is_valid = (first >= b'a' && first <= b'z')
            || (first >= b'A' && first <= b'Z')
            || (first >= b'0' && first <= b'9')
            || first == b'_';
        if !first_is_valid {
            ::const_panic::concat_panic!(
                "\nrecord map name must begin with an ASCII letter, digit, or underscore",
                "\nname: ",
                name,
                "\nfirst byte: ",
                first,
            );
        }

        let mut index = 0;
        while index < name_bytes.len() {
            let byte = name_bytes[index];
            let is_valid = (byte >= b'a' && byte <= b'z')
                || (byte >= b'A' && byte <= b'Z')
                || (byte >= b'0' && byte <= b'9')
                || byte == b'_'
                || byte == b'-'
                || byte == b'.';
            if !is_valid {
                ::const_panic::concat_panic!(
                    "\nrecord map name may contain only ASCII letters, digits, '_', '-', and '.'",
                    "\nname: ",
                    name,
                    "\nbyte index: ",
                    index,
                    "\nbyte: ",
                    byte,
                );
            }
            index += 1;
        }

        let last = name_bytes[name_bytes.len() - 1];
        if last == b'-' || last == b'.' {
            ::const_panic::concat_panic!(
                "\nrecord map name must not end with '-' or '.'",
                "\nname: ",
                name,
                "\nlast byte: ",
                last,
            );
        }

        let Some(version) = core::num::NonZeroU64::new(version) else {
            ::const_panic::concat_panic!(
                "\nrecord map version must be greater than zero",
                "\nversion: ",
                version,
            );
        };

        let mut digit_count = 1;
        let mut remaining = version.get();
        while remaining >= 10 {
            digit_count += 1;
            remaining /= 10;
        }

        let physical_name_len = name_bytes.len() + VERSION_SEPARATOR.len() + digit_count;

        assert!(
            physical_name_len <= MapIdentity::MAX_RECORD_PHYSICAL_NAME_LEN,
            "valid record-map identity exceeds its reserved inline capacity",
        );

        let mut physical_name = [0; MapIdentity::MAX_PHYSICAL_NAME_LEN];

        index = 0;
        while index < name_bytes.len() {
            physical_name[index] = name_bytes[index];
            index += 1;
        }
        let version_separator = VERSION_SEPARATOR.as_bytes();
        let mut separator_index = 0;
        while separator_index < version_separator.len() {
            physical_name[index] = version_separator[separator_index];
            index += 1;
            separator_index += 1;
        }

        remaining = version.get();
        let mut digit_index = physical_name_len;
        while remaining != 0 {
            digit_index -= 1;
            physical_name[digit_index] = b'0' + (remaining % 10) as u8;
            remaining /= 10;
        }

        debug_assert!(digit_index == name_bytes.len() + VERSION_SEPARATOR.len());

        Self(MapIdentity::new(
            physical_name,
            name_bytes.len(),
            physical_name_len,
            version,
        ))
    }

    /// The stable application-assigned record-map name.
    pub fn name(&self) -> &str {
        self.0.name()
    }

    /// The record-map version.
    pub const fn version(&self) -> u64 {
        self.0.version()
    }

    /// The complete record-map name passed to redb.
    pub fn physical_name(&self) -> &str {
        self.0.physical_name()
    }
}

impl core::fmt::Debug for RecordMapIdentity {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("RecordMapIdentity")
            .field("name", &self.name())
            .field("version", &self.version())
            .field("physical_name", &self.physical_name())
            .finish()
    }
}

impl core::fmt::Display for RecordMapIdentity {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.physical_name())
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct IndexIdentity(IndexMapIdentity);

impl IndexIdentity {
    /// Creates a single-value index identity within a record map's namespace.
    ///
    /// Field names must be non-empty ASCII Rust identifiers no longer than 128
    /// bytes. Raw identifiers use their logical name without the `r#` prefix.
    ///
    /// The index has no independent version. Its physical identity changes
    /// whenever the supplied record identity's version changes.
    #[track_caller]
    pub const fn new(record: RecordMapIdentity, field: &str) -> Self {
        Self(IndexMapIdentity::new(record, field, SINGLE_INDEX_TYPE))
    }

    /// The complete stable index name.
    pub fn name(&self) -> &str {
        self.0.name()
    }

    /// The version inherited from the record map.
    pub const fn version(&self) -> u64 {
        self.0.version()
    }

    /// The complete index-map name passed to redb.
    pub fn physical_name(&self) -> &str {
        self.0.physical_name()
    }
}

impl core::fmt::Debug for IndexIdentity {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("IndexIdentity")
            .field("name", &self.name())
            .field("record_version", &self.version())
            .field("physical_name", &self.physical_name())
            .finish()
    }
}

impl core::fmt::Display for IndexIdentity {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.physical_name())
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct MultimapIndexIdentity(IndexMapIdentity);

impl MultimapIndexIdentity {
    /// Creates a multimap index identity within a record map's namespace.
    ///
    /// Field names must be non-empty ASCII Rust identifiers no longer than 128
    /// bytes. Raw identifiers use their logical name without the `r#` prefix.
    ///
    /// The index has no independent version. Its physical identity changes
    /// whenever the supplied record identity's version changes.
    #[track_caller]
    pub const fn new(record: RecordMapIdentity, field: &str) -> Self {
        Self(IndexMapIdentity::new(record, field, MULTIMAP_INDEX_TYPE))
    }

    /// The complete stable index name.
    pub fn name(&self) -> &str {
        self.0.name()
    }

    /// The version inherited from the record map.
    pub const fn version(&self) -> u64 {
        self.0.version()
    }

    /// The complete index-map name passed to redb.
    pub fn physical_name(&self) -> &str {
        self.0.physical_name()
    }
}

impl core::fmt::Debug for MultimapIndexIdentity {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("MultimapIndexIdentity")
            .field("name", &self.name())
            .field("record_version", &self.version())
            .field("physical_name", &self.physical_name())
            .finish()
    }
}

impl core::fmt::Display for MultimapIndexIdentity {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.physical_name())
    }
}

/// An error returned when a physical map name cannot be parsed.
#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct ParseMapIdentityError(String);

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct IndexMapIdentity(MapIdentity);

impl IndexMapIdentity {
    /// Creates an index identity within a record map's identity namespace.
    ///
    /// The physical form is
    /// `{record}:v{version}:index:{field}:{index_type}`.
    #[track_caller]
    const fn new(record: RecordMapIdentity, field: &str, index_type: &str) -> Self {
        let field = field.as_bytes();
        if field.is_empty() {
            ::const_panic::concat_panic!("\nindex field name must not be empty");
        }

        if field.len() > MapIdentity::MAX_INDEX_FIELD_NAME_LEN {
            ::const_panic::concat_panic!(
                "\nindex field name exceeds RedbDber's maximum length",
                "\nfield: ",
                field,
                "\nlength: ",
                field.len(),
                "\nmaximum length: ",
                MapIdentity::MAX_INDEX_FIELD_NAME_LEN,
            );
        }

        let first = field[0];
        if !first.is_ascii_alphabetic() && first != b'_' {
            ::const_panic::concat_panic!(
                "\nindex field name must begin with an ASCII letter or underscore",
                "\nfield: ",
                field,
                "\nfirst byte: ",
                first,
            );
        }
        if field.len() == 1 && first == b'_' {
            ::const_panic::concat_panic!("\nindex field name must not be `_`");
        }

        let mut index = 1;
        while index < field.len() {
            let byte = field[index];
            if !byte.is_ascii_alphanumeric() && byte != b'_' {
                ::const_panic::concat_panic!(
                    "\nindex field names may contain only ASCII letters, digits, and underscores",
                    "\nfield: ",
                    field,
                    "\nbyte index: ",
                    index,
                    "\nbyte: ",
                    byte,
                );
            }
            index += 1;
        }

        let index_type = index_type.as_bytes();
        if index_type.is_empty() {
            ::const_panic::concat_panic!("\nindex type name must not be empty");
        }

        if index_type.len() > MapIdentity::MAX_INDEX_TYPE_NAME_LEN {
            ::const_panic::concat_panic!(
                "\ninternal index type name exceeds the reserved maximum length",
                "\nindex type: ",
                index_type,
                "\nlength: ",
                index_type.len(),
                "\nmaximum length: ",
                MapIdentity::MAX_INDEX_TYPE_NAME_LEN,
            );
        }

        index = 0;
        while index < index_type.len() {
            if !index_type[index].is_ascii() || index_type[index] == b':' {
                ::const_panic::concat_panic!(
                    "\nindex type names must be ASCII and must not contain ':'",
                    "\nindex type: ",
                    index_type,
                    "\nbyte index: ",
                    index,
                );
            }
            index += 1;
        }

        let record_physical_name_len = record.0.physical_name_len as usize;
        let physical_name_len = record_physical_name_len
            + INDEX_NAMESPACE.len()
            + field.len()
            + INDEX_TYPE_SEPARATOR.len()
            + index_type.len();

        assert!(
            physical_name_len <= MapIdentity::MAX_PHYSICAL_NAME_LEN,
            "valid index identity exceeds its reserved inline capacity",
        );

        let mut physical_name = [0; MapIdentity::MAX_PHYSICAL_NAME_LEN];
        let mut write_index = 0;

        while write_index < record_physical_name_len {
            physical_name[write_index] = record.0.physical_name[write_index];
            write_index += 1;
        }

        let index_namespace = INDEX_NAMESPACE.as_bytes();
        index = 0;
        while index < index_namespace.len() {
            physical_name[write_index] = index_namespace[index];
            write_index += 1;
            index += 1;
        }

        index = 0;
        while index < field.len() {
            physical_name[write_index] = field[index];
            write_index += 1;
            index += 1;
        }

        let index_type_separator = INDEX_TYPE_SEPARATOR.as_bytes();
        index = 0;
        while index < index_type_separator.len() {
            physical_name[write_index] = index_type_separator[index];
            write_index += 1;
            index += 1;
        }

        index = 0;
        while index < index_type.len() {
            physical_name[write_index] = index_type[index];
            write_index += 1;
            index += 1;
        }

        debug_assert!(write_index == physical_name_len);

        Self(MapIdentity::new(
            physical_name,
            physical_name_len,
            physical_name_len,
            record.0.version,
        ))
    }

    fn name(&self) -> &str {
        self.0.name()
    }

    const fn version(&self) -> u64 {
        self.0.version()
    }

    fn physical_name(&self) -> &str {
        self.0.physical_name()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct MapIdentity {
    physical_name: [u8; Self::MAX_PHYSICAL_NAME_LEN],
    name_len: u8,
    physical_name_len: u8,
    version: core::num::NonZeroU64,
}

impl MapIdentity {
    /// Maximum ASCII byte length of a stable record-map name.
    const MAX_RECORD_NAME_LEN: usize = 64;

    /// Maximum ASCII byte length of an index field name.
    const MAX_INDEX_FIELD_NAME_LEN: usize = 128;

    /// Decimal digits required to encode `u64::MAX`.
    const MAX_VERSION_DIGITS: usize = 20;

    /// Longest internally supported index-type name.
    const MAX_INDEX_TYPE_NAME_LEN: usize = if SINGLE_INDEX_TYPE.len() > MULTIMAP_INDEX_TYPE.len() {
        SINGLE_INDEX_TYPE.len()
    } else {
        MULTIMAP_INDEX_TYPE.len()
    };

    /// Maximum encoded length of a record-map identity.
    const MAX_RECORD_PHYSICAL_NAME_LEN: usize =
        Self::MAX_RECORD_NAME_LEN + VERSION_SEPARATOR.len() + Self::MAX_VERSION_DIGITS;

    /// Inline capacity sufficient for the largest valid encoded map identity.
    const MAX_PHYSICAL_NAME_LEN: usize = Self::MAX_RECORD_PHYSICAL_NAME_LEN
        + INDEX_NAMESPACE.len()
        + Self::MAX_INDEX_FIELD_NAME_LEN
        + INDEX_TYPE_SEPARATOR.len()
        + Self::MAX_INDEX_TYPE_NAME_LEN;

    const fn new(
        physical_name: [u8; Self::MAX_PHYSICAL_NAME_LEN],
        name_len: usize,
        physical_name_len: usize,
        version: core::num::NonZeroU64,
    ) -> Self {
        assert!(name_len <= physical_name_len);
        assert!(physical_name_len <= Self::MAX_PHYSICAL_NAME_LEN);
        assert!(name_len <= u8::MAX as usize);
        assert!(physical_name_len <= u8::MAX as usize);

        #[cfg(debug_assertions)]
        {
            let mut index = physical_name_len;
            while index < Self::MAX_PHYSICAL_NAME_LEN {
                debug_assert!(
                    physical_name[index] == 0,
                    "unused physical map-name bytes must remain zero for canonical Eq and Hash"
                );
                index += 1;
            }
        }

        Self {
            physical_name,
            name_len: name_len as u8,
            physical_name_len: physical_name_len as u8,
            version,
        }
    }

    fn name(&self) -> &str {
        core::str::from_utf8(&self.physical_name[..self.name_len as usize])
            .expect("MapIdentity contains only validated ASCII")
    }

    const fn version(&self) -> u64 {
        self.version.get()
    }

    fn physical_name(&self) -> &str {
        core::str::from_utf8(&self.physical_name[..self.physical_name_len as usize])
            .expect("MapIdentity contains only validated ASCII")
    }
}

//
// I'm not totally sure we will actually *need* `ParsedMapIdentity` this since we are just doing an equality check. In that case we can just return the bad string as is without parsing.
// So we may end up removing this type entirely.
//

/// A public identity reconstructed from its physical map name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ParsedMapIdentity {
    /// A persistent record-map identity.
    RecordMap(RecordMapIdentity),
    /// A single-value index identity.
    Index(IndexIdentity),
    /// A multimap index identity.
    MultimapIndex(MultimapIndexIdentity),
}

impl ParsedMapIdentity {
    /// Parses a canonical physical map name emitted by a public identity type.
    pub fn parse(physical_name: &str) -> Result<Self, ParseMapIdentityError> {
        let bytes = physical_name.as_bytes();

        if bytes.is_empty() {
            return Err(ParseMapIdentityError(
                "physical map name must not be empty".into(),
            ));
        }
        if let Some(index) = bytes.iter().position(|byte| !byte.is_ascii()) {
            return Err(ParseMapIdentityError(format!(
                "physical map name contains a non-ASCII byte at byte index {index} (byte: {})",
                bytes[index],
            )));
        }

        let Some((record_name, suffix)) = physical_name.split_once(VERSION_SEPARATOR) else {
            return Err(ParseMapIdentityError(
                "physical map name is missing the `:v` version separator".into(),
            ));
        };
        let record_name_bytes = record_name.as_bytes();

        if record_name_bytes.is_empty() {
            return Err(ParseMapIdentityError(
                "record map name must not be empty".into(),
            ));
        }
        if record_name_bytes.len() > MapIdentity::MAX_RECORD_NAME_LEN {
            return Err(ParseMapIdentityError(format!(
                "record map name exceeds the maximum length of {} bytes (length: {})",
                MapIdentity::MAX_RECORD_NAME_LEN,
                record_name_bytes.len(),
            )));
        }

        let first = record_name_bytes[0];
        if !first.is_ascii_alphanumeric() && first != b'_' {
            return Err(ParseMapIdentityError(format!(
                "record map name must begin with an ASCII letter, digit, or underscore (byte: {first})",
            )));
        }
        if let Some(index) = record_name_bytes
            .iter()
            .position(|&byte| !byte.is_ascii_alphanumeric() && !matches!(byte, b'_' | b'-' | b'.'))
        {
            return Err(ParseMapIdentityError(format!(
                "record map name contains an invalid byte at byte index {index} (byte: {})",
                record_name_bytes[index],
            )));
        }
        if record_name_bytes.ends_with(b"-") || record_name_bytes.ends_with(b".") {
            return Err(ParseMapIdentityError(
                "record map name must not end with '-' or '.'".into(),
            ));
        }

        let (version, index) = match suffix.split_once(INDEX_TYPE_SEPARATOR) {
            Some((version, suffix)) => {
                let Some(index) = suffix.strip_prefix(&INDEX_NAMESPACE[1..]) else {
                    return Err(ParseMapIdentityError(format!(
                        "physical map name has an unsupported suffix; expected `{INDEX_NAMESPACE}`"
                    )));
                };
                (version, Some(index))
            }
            None => (suffix, None),
        };

        if version.is_empty() {
            return Err(ParseMapIdentityError(
                "physical map name contains an empty version".into(),
            ));
        }
        if !version.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(ParseMapIdentityError(format!(
                "physical map version must contain only decimal digits (version: {version})",
            )));
        }
        if version.starts_with('0') {
            let message = if version == "0" {
                "physical map version must be greater than zero"
            } else {
                "physical map version must not contain leading zeroes"
            };
            return Err(ParseMapIdentityError(message.into()));
        }

        let version = version.parse::<u64>().map_err(|error| {
            ParseMapIdentityError(format!("physical map version is invalid: {error}"))
        })?;
        let record = RecordMapIdentity::new(record_name, version);

        let Some(index) = index else {
            return Ok(Self::RecordMap(record));
        };
        let Some((field, index_type)) = index.split_once(INDEX_TYPE_SEPARATOR) else {
            return Err(ParseMapIdentityError(
                "index physical name is missing the `:<index_type>` suffix".into(),
            ));
        };
        if field.is_empty() {
            return Err(ParseMapIdentityError(
                "index field name must not be empty".into(),
            ));
        }
        if field.len() > MapIdentity::MAX_INDEX_FIELD_NAME_LEN {
            return Err(ParseMapIdentityError(format!(
                "index field name exceeds the maximum length of {} bytes (length: {})",
                MapIdentity::MAX_INDEX_FIELD_NAME_LEN,
                field.len(),
            )));
        }
        let field_bytes = field.as_bytes();
        let first = field_bytes[0];
        if !first.is_ascii_alphabetic() && first != b'_' {
            return Err(ParseMapIdentityError(format!(
                "index field name must begin with an ASCII letter or underscore (byte: {first})",
            )));
        }
        if field_bytes.len() == 1 && first == b'_' {
            return Err(ParseMapIdentityError(
                "index field name must not be `_`".into(),
            ));
        }
        let mut field_index = 1;
        while field_index < field_bytes.len() {
            let byte = field_bytes[field_index];
            if !byte.is_ascii_alphanumeric() && byte != b'_' {
                return Err(ParseMapIdentityError(format!(
                    "index field name contains an invalid byte at byte index {field_index} (byte: {byte})",
                )));
            }
            field_index += 1;
        }
        if index_type.is_empty() {
            return Err(ParseMapIdentityError(
                "index type name must not be empty".into(),
            ));
        }

        match index_type {
            SINGLE_INDEX_TYPE => Ok(Self::Index(IndexIdentity::new(record, field))),
            MULTIMAP_INDEX_TYPE => Ok(Self::MultimapIndex(MultimapIndexIdentity::new(
                record, field,
            ))),
            _ => Err(ParseMapIdentityError(format!(
                "index type must be `single` or `multimap` (index type: {index_type})",
            ))),
        }
    }

    /// The complete map name passed to redb.
    pub fn physical_name(&self) -> &str {
        match self {
            Self::RecordMap(identity) => identity.physical_name(),
            Self::Index(identity) => identity.physical_name(),
            Self::MultimapIndex(identity) => identity.physical_name(),
        }
    }

    /// The record-map version carried by this identity.
    pub const fn version(&self) -> u64 {
        match self {
            Self::RecordMap(identity) => identity.version(),
            Self::Index(identity) => identity.version(),
            Self::MultimapIndex(identity) => identity.version(),
        }
    }
}

impl core::str::FromStr for ParsedMapIdentity {
    type Err = ParseMapIdentityError;

    fn from_str(physical_name: &str) -> Result<Self, Self::Err> {
        Self::parse(physical_name)
    }
}

impl core::fmt::Display for ParsedMapIdentity {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.physical_name())
    }
}
