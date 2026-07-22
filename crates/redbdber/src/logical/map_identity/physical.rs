use std::num::NonZeroU64;

const VERSION_SEPARATOR: &str = ":v";
const COMPONENT_SEPARATOR: &str = ":";
const MAX_RECORD_NAME_LEN: usize = 64;
const RECORD_NAMESPACE: &str = ":record:";
const INDEX_MANIFEST_PREFIX: &str = ":indexes:[";
const INDEX_MANIFEST_SUFFIX: &str = "]";
const INDEX_NAMESPACE: &str = ":index:";
const MANIFEST_ENTRY_SEPARATOR: &str = ",";
const MAX_INDEX_FIELD_NAME_LEN: usize = 128;
const RECORD_INDEXES_PREFIX: &str = "indexes:[";
const MULTIMAP_INDEXES_PREFIX: &str = "indexes:";

#[derive(Debug, thiserror::Error)]
pub enum PhysicalTableNameParseErr {
    #[error("physical map table name is empty")]
    PhysicalTableNameEmpty,

    #[error(
        "physical map name contains a non-ASCII byte at byte index \
         {byte_index} (byte: {byte}): {physical_name}"
    )]
    PhysicalTableNameNonAscii {
        physical_name: String,
        byte_index: usize,
        byte: u8,
    },

    #[error("record name is empty")]
    RecordNameEmpty,

    #[error(
        "record name exceeds {MAX_RECORD_NAME_LEN} bytes \
         (length: {length})"
    )]
    RecordNameExceedsMaxLength { length: usize },

    #[error("record name has an invalid first byte: {byte}")]
    RecordNameInvalidFirstByte { byte: u8 },

    #[error("record name has an invalid byte: {byte}")]
    RecordNameInvalidByte { byte: u8 },

    #[error("record name has an invalid final byte: {byte}")]
    RecordNameInvalidFinalByte { byte: u8 },

    #[error(
        "physical map name is missing the '{VERSION_SEPARATOR}' \
         version separator: {physical_name}"
    )]
    VersionSeparatorMissing { physical_name: String },

    #[error("version must be a non-zero decimal integer without leading zeroes")]
    VersionInvalidFormat,

    #[error("version exceeds u64::MAX")]
    VersionExceedsMaxValue,

    #[error(
        "physical map name is missing the role separator \
         '{COMPONENT_SEPARATOR}': {physical_name}"
    )]
    RoleSeparatorMissing { physical_name: String },

    #[error("physical map role is missing its payload: {physical_name}")]
    RolePayloadMissing { physical_name: String },

    #[error("physical map role is missing or unsupported: {0}")]
    MapRoleDecoding(String),

    #[error("physical map kind is missing or unsupported: {0}")]
    MapKindDecoding(String),

    #[error(
        "single record map is missing its indexes component: \
         {physical_name}"
    )]
    SingleRecordIndexesMissing { physical_name: String },

    #[error(
        "single record indexes must start with \
         '{RECORD_INDEXES_PREFIX}': {physical_name}"
    )]
    SingleRecordIndexesPrefixMissing { physical_name: String },

    #[error("single record indexes must end with ']': {physical_name}")]
    SingleRecordIndexesSuffixMissing { physical_name: String },

    #[error("multimap record maps cannot declare indexes: {physical_name}")]
    MultimapRecordHasIndexes { physical_name: String },

    #[error(
        "multimap record map has unsupported trailing data \
         '{trailing}': {physical_name}"
    )]
    MultimapRecordTrailingData {
        physical_name: String,
        trailing: String,
    },

    #[error("record indexes contain an empty entry: {physical_name}")]
    RecordIndexEntryEmpty { physical_name: String },

    #[error("index '{index}' is missing its map kind: {physical_name}")]
    IndexKindMissing {
        physical_name: String,
        index: String,
    },

    #[error("index field is empty")]
    IndexFieldEmpty,

    #[error(
        "index field '{field}' exceeds {MAX_RECORD_NAME_LEN} bytes \
         (length: {length})"
    )]
    IndexFieldExceedsMaxLength { field: String, length: usize },

    #[error("index field '{field}' has an invalid first byte: {byte}")]
    IndexFieldInvalidFirstByte { field: String, byte: u8 },

    #[error("index field '{field}' has an invalid byte: {byte}")]
    IndexFieldInvalidByte { field: String, byte: u8 },

    #[error("index field '{field}' has an invalid final byte: {byte}")]
    IndexFieldInvalidFinalByte { field: String, byte: u8 },

    #[error(
        "record index field '{field}' occurs more than once: \
         {physical_name}"
    )]
    RecordIndexDuplicate {
        physical_name: String,
        field: String,
    },

    #[error(
        "record index fields are not encoded in ascending order: \
         '{field}' follows '{previous_field}': {physical_name}"
    )]
    RecordIndexesOutOfOrder {
        physical_name: String,
        previous_field: String,
        field: String,
    },
}

enum PhysicalTableName<'a> {
    SingleRecord {
        physical_name: &'a str,
        record_name: Name<'a>,
        version: Version,
        /// The already-validated `field:kind,field:kind,...` manifest body
        /// (no brackets). Kept as a borrowed slice rather than a `Vec<Index>`
        /// so a successful parse never allocates; walk it via `Self::indexes`.
        indexes_manifest: &'a str,
        index_count: usize,
    },

    MultimapRecord {
        physical_name: &'a str,
        record_name: Name<'a>,
        version: Version,
    },

    Index {
        physical_name: &'a str,
        record_name: Name<'a>,
        version: Version,
        index: Index<'a>,
    },
}

impl<'a> PhysicalTableName<'a> {
    /// Lazily re-walks an already-validated manifest without allocating.
    /// `try_decode` proved every entry's structure and character set before
    /// this is ever called, so re-parsing here only splits on the separators
    /// it already confirmed are present; it does not repeat validation.
    #[allow(dead_code)]
    fn indexes(indexes_manifest: &'a str) -> impl Iterator<Item = Index<'a>> {
        indexes_manifest
            .split(',')
            .filter(|entry| !entry.is_empty())
            .map(|entry| {
                let (field, kind) = entry
                    .split_once(COMPONENT_SEPARATOR)
                    .expect("manifest entry was already validated by try_decode");
                let kind = Kind::try_decode(kind)
                    .expect("manifest entry was already validated by try_decode");
                Index { field, kind }
            })
    }
}

impl<'a> PhysicalTableName<'a> {
    fn try_decode(physical_table_name: &'a str) -> Result<Self, PhysicalTableNameParseErr> {
        if physical_table_name.is_empty() {
            return Err(PhysicalTableNameParseErr::PhysicalTableNameEmpty);
        }

        // `str::is_ascii` scans word-at-a-time rather than byte-by-byte, so
        // it is much cheaper than the equivalent `bytes().find(...)` loop on
        // the common (fully-ASCII) path. The slow scan only runs to pin down
        // the exact offending byte when this fast check actually fails.
        if !physical_table_name.is_ascii() {
            let byte_index = physical_table_name
                .bytes()
                .position(|byte| !byte.is_ascii())
                .expect("is_ascii() returned false, so a non-ASCII byte exists");
            return Err(PhysicalTableNameParseErr::PhysicalTableNameNonAscii {
                physical_name: physical_table_name.to_owned(),
                byte_index,
                byte: physical_table_name.as_bytes()[byte_index],
            });
        }

        let Some((record_name, version_and_role)) =
            physical_table_name.split_once(VERSION_SEPARATOR)
        else {
            return Err(PhysicalTableNameParseErr::VersionSeparatorMissing {
                physical_name: physical_table_name.to_owned(),
            });
        };

        let record_name = Name::try_new(record_name)?;

        let Some((version, role_and_payload)) = version_and_role.split_once(COMPONENT_SEPARATOR)
        else {
            return Err(PhysicalTableNameParseErr::RoleSeparatorMissing {
                physical_name: physical_table_name.to_owned(),
            });
        };

        let version = Version::try_new(version)?;

        let Some((role, payload)) = role_and_payload.split_once(COMPONENT_SEPARATOR) else {
            return Err(PhysicalTableNameParseErr::RolePayloadMissing {
                physical_name: physical_table_name.to_owned(),
            });
        };

        match Role::try_decode(role)? {
            Role::Record => {
                let (kind, trailing) = match payload.split_once(COMPONENT_SEPARATOR) {
                    Some((kind, trailing)) => (kind, Some(trailing)),
                    None => (payload, None),
                };

                match Kind::try_decode(kind)? {
                    Kind::Single => {
                        let Some(indexes) = trailing else {
                            return Err(PhysicalTableNameParseErr::SingleRecordIndexesMissing {
                                physical_name: physical_table_name.to_owned(),
                            });
                        };

                        let Some(indexes) = indexes.strip_prefix(RECORD_INDEXES_PREFIX) else {
                            return Err(
                                PhysicalTableNameParseErr::SingleRecordIndexesPrefixMissing {
                                    physical_name: physical_table_name.to_owned(),
                                },
                            );
                        };

                        let Some(indexes) = indexes.strip_suffix(']') else {
                            return Err(
                                PhysicalTableNameParseErr::SingleRecordIndexesSuffixMissing {
                                    physical_name: physical_table_name.to_owned(),
                                },
                            );
                        };

                        // Validate and count the manifest entries in place,
                        // tracking only the previous field for the
                        // uniqueness/ordering check. This keeps parsing
                        // allocation-free: the manifest itself is stored as a
                        // borrowed slice, and callers that need the parsed
                        // entries walk it lazily via `Self::indexes`.
                        let mut index_count = 0usize;
                        let mut previous_field: Option<&str> = None;

                        if !indexes.is_empty() {
                            for encoded_index in indexes.split(',') {
                                if encoded_index.is_empty() {
                                    return Err(PhysicalTableNameParseErr::RecordIndexEntryEmpty {
                                        physical_name: physical_table_name.to_owned(),
                                    });
                                }

                                let index = Index::try_decode(encoded_index, physical_table_name)?;

                                if let Some(previous_field) = previous_field {
                                    if previous_field == index.field {
                                        return Err(
                                            PhysicalTableNameParseErr::RecordIndexDuplicate {
                                                physical_name: physical_table_name.to_owned(),
                                                field: index.field.to_owned(),
                                            },
                                        );
                                    }

                                    if previous_field > index.field {
                                        return Err(
                                            PhysicalTableNameParseErr::RecordIndexesOutOfOrder {
                                                physical_name: physical_table_name.to_owned(),
                                                previous_field: previous_field.to_owned(),
                                                field: index.field.to_owned(),
                                            },
                                        );
                                    }
                                }

                                previous_field = Some(index.field);
                                index_count += 1;
                            }
                        }

                        Ok(Self::SingleRecord {
                            physical_name: physical_table_name,
                            record_name,
                            version,
                            indexes_manifest: indexes,
                            index_count,
                        })
                    }

                    Kind::Multimap => {
                        if let Some(trailing) = trailing {
                            if trailing.starts_with(MULTIMAP_INDEXES_PREFIX) {
                                return Err(PhysicalTableNameParseErr::MultimapRecordHasIndexes {
                                    physical_name: physical_table_name.to_owned(),
                                });
                            }

                            return Err(PhysicalTableNameParseErr::MultimapRecordTrailingData {
                                physical_name: physical_table_name.to_owned(),
                                trailing: trailing.to_owned(),
                            });
                        }

                        Ok(Self::MultimapRecord {
                            physical_name: physical_table_name,
                            record_name,
                            version,
                        })
                    }
                }
            }

            Role::Index => {
                let index = Index::try_decode(payload, physical_table_name)?;

                Ok(Self::Index {
                    physical_name: physical_table_name,
                    record_name,
                    version,
                    index,
                })
            }
        }
    }
}

struct Name<'a>(&'a str);

impl<'a> Name<'a> {
    fn try_new(record_name: &'a str) -> Result<Self, PhysicalTableNameParseErr> {
        let bytes = record_name.as_bytes();

        let Some(first) = bytes.first().copied() else {
            return Err(PhysicalTableNameParseErr::RecordNameEmpty);
        };

        if bytes.len() > MAX_RECORD_NAME_LEN {
            return Err(PhysicalTableNameParseErr::RecordNameExceedsMaxLength {
                length: bytes.len(),
            });
        }

        if !first.is_ascii_alphanumeric() && first != b'_' {
            return Err(PhysicalTableNameParseErr::RecordNameInvalidFirstByte { byte: first });
        }

        if let Some(byte) = bytes.iter().copied().find(|byte| {
            !byte.is_ascii_alphanumeric() && *byte != b'_' && *byte != b'-' && *byte != b'.'
        }) {
            return Err(PhysicalTableNameParseErr::RecordNameInvalidByte { byte });
        }

        let Some(last) = bytes.last().copied() else {
            return Err(PhysicalTableNameParseErr::RecordNameEmpty);
        };

        if last == b'-' || last == b'.' {
            return Err(PhysicalTableNameParseErr::RecordNameInvalidFinalByte { byte: last });
        }

        Ok(Self(record_name))
    }
}

struct Version(NonZeroU64);

impl Version {
    fn try_new(version: &str) -> Result<Self, PhysicalTableNameParseErr> {
        if version.is_empty()
            || version.starts_with('0')
            || !version.bytes().all(|byte| byte.is_ascii_digit())
        {
            return Err(PhysicalTableNameParseErr::VersionInvalidFormat);
        }

        version
            .parse::<NonZeroU64>()
            .map(Self)
            .map_err(|_| PhysicalTableNameParseErr::VersionExceedsMaxValue)
    }
}

struct Index<'a> {
    field: &'a str,
    kind: Kind,
}

impl<'a> Index<'a> {
    fn try_decode(
        encoded: &'a str,
        physical_name: &str,
    ) -> Result<Self, PhysicalTableNameParseErr> {
        let Some((field, kind)) = encoded.split_once(COMPONENT_SEPARATOR) else {
            return Err(PhysicalTableNameParseErr::IndexKindMissing {
                physical_name: physical_name.to_owned(),
                index: encoded.to_owned(),
            });
        };

        let bytes = field.as_bytes();

        let Some(first) = bytes.first().copied() else {
            return Err(PhysicalTableNameParseErr::IndexFieldEmpty);
        };

        if bytes.len() > MAX_RECORD_NAME_LEN {
            return Err(PhysicalTableNameParseErr::IndexFieldExceedsMaxLength {
                field: field.to_owned(),
                length: bytes.len(),
            });
        }

        if !first.is_ascii_alphanumeric() && first != b'_' {
            return Err(PhysicalTableNameParseErr::IndexFieldInvalidFirstByte {
                field: field.to_owned(),
                byte: first,
            });
        }

        if let Some(byte) = bytes.iter().copied().find(|byte| {
            !byte.is_ascii_alphanumeric() && *byte != b'_' && *byte != b'-' && *byte != b'.'
        }) {
            return Err(PhysicalTableNameParseErr::IndexFieldInvalidByte {
                field: field.to_owned(),
                byte,
            });
        }

        let Some(last) = bytes.last().copied() else {
            return Err(PhysicalTableNameParseErr::IndexFieldEmpty);
        };

        if last == b'-' || last == b'.' {
            return Err(PhysicalTableNameParseErr::IndexFieldInvalidFinalByte {
                field: field.to_owned(),
                byte: last,
            });
        }

        Ok(Self {
            field,
            kind: Kind::try_decode(kind)?,
        })
    }
}

enum Role {
    Record,
    Index,
}

impl Role {
    const RECORD: &str = "record";
    const INDEX: &str = "index";

    fn try_decode(encoded: &str) -> Result<Self, PhysicalTableNameParseErr> {
        match encoded {
            Self::RECORD => Ok(Self::Record),
            Self::INDEX => Ok(Self::Index),
            _ => Err(PhysicalTableNameParseErr::MapRoleDecoding(
                encoded.to_owned(),
            )),
        }
    }
}

enum Kind {
    Single,
    Multimap,
}

impl Kind {
    const SINGLE: &str = "single";
    const MULTIMAP: &str = "multimap";

    fn try_decode(encoded: &str) -> Result<Self, PhysicalTableNameParseErr> {
        match encoded {
            Self::SINGLE => Ok(Self::Single),
            Self::MULTIMAP => Ok(Self::Multimap),
            _ => Err(PhysicalTableNameParseErr::MapKindDecoding(
                encoded.to_owned(),
            )),
        }
    }
}
