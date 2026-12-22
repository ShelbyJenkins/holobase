use super::*;

#[derive(Debug, thiserror::Error)]
pub enum PhysicalParseErr {
    #[error("physical_table_name_str cannot be empty")]
    PhysicalTableNameEmpty,

    #[error(
        "physical_table_name_str is missing a record identifier open '{0}' or closing '{1}' delimiter",
        Physical::RECORD_ID_OPEN,
        Physical::RECORD_ID_CLOSE
    )]
    RecordIdDelimter,

    #[error("invalid record identifier: {0}")]
    RecordId(#[from] RecordIdParseErr),

    #[error(
        "the map kind encoded in `physical_table_name` ( {schema_map_kind}) does not match it's redb table type ( {redb_map_kind})"
    )]
    MapKindMismatch {
        schema_map_kind: MapKind,
        redb_map_kind: MapKind,
    },

    #[error(
        "invalid logical table type: only '{0}' or '{1}' are valid logical table types",
        LogicalType::RECORD_PREFIX,
        LogicalType::INDEX_PREFIX
    )]
    InvalidLogicalType,

    #[error(
        "invalid physical table kind: only '{0}', '{1}', or '{2}' are valid record kinds",
        RecordKind::UNINDEXED_SET,
        RecordKind::INDEXED_SET,
        RecordKind::MAP
    )]
    InvalidRecordKind,

    #[error("indexes are not allowed for this record kind: {0}")]
    RecordKindDoesNotSupportIndexes(RecordKind),

    #[error("indexed set manifest must not be missing or contain an empty list '[ ]'")]
    IndexedSetHasNoIndexes,

    #[error(
        "index manifest is missing its '{0}' prefix or '{1}' suffix",
        Record::INDEX_MANIFEST_OPEN,
        Record::INDEX_MANIFEST_CLOSE
    )]
    IndexManifestMissingPrefixOrSuffix,

    #[error("index fields must be sorted")]
    IndexManifestOutOfOrder,

    #[error("index field is declared more than once")]
    IndexManifestDuplicate,

    #[error("index manifest contains an empty index")]
    EmptyIndexStr,

    #[error(
        "index manifest entry is missing its '{0}' separator",
        Index::SEPARATOR
    )]
    MissingIndexSep,

    #[error("invalid index field: {0}")]
    IndexField(#[from] FieldErr),

    #[error(
        "invalid physical table kind: only '{0}' or '{1}' are valid record kinds",
        MapKind::SET,
        MapKind::MAP
    )]
    InvalidIndexKind,
}

pub enum PhysicalDecode {
    Decoded(Physical),
    Scoped {
        record_id: RecordIdentifier,
        source: PhysicalParseErr,
    },
    Unscoped {
        physical_table_name: String,
        source: PhysicalParseErr,
    },
}

impl PhysicalDecode {
    pub fn decode(redb_map_kind: MapKind, physical_table_name_str: &str) -> Self {
        if physical_table_name_str.is_empty() {
            return Self::Unscoped {
                physical_table_name: physical_table_name_str.to_owned(),
                source: PhysicalParseErr::PhysicalTableNameEmpty,
            };
        }

        let Some(rest) = physical_table_name_str.strip_prefix(Physical::RECORD_ID_OPEN) else {
            return Self::Unscoped {
                physical_table_name: physical_table_name_str.to_owned(),
                source: PhysicalParseErr::RecordIdDelimter,
            };
        };

        let Some((record_id_str, logical_table_str)) = rest.split_once(Physical::RECORD_ID_CLOSE)
        else {
            return Self::Unscoped {
                physical_table_name: physical_table_name_str.to_owned(),
                source: PhysicalParseErr::RecordIdDelimter,
            };
        };

        let record_id = match RecordIdentifier::decode(record_id_str) {
            Ok(record_id) => record_id,
            Err(source) => {
                return Self::Unscoped {
                    physical_table_name: physical_table_name_str.to_owned(),
                    source: source.into(),
                };
            }
        };

        match LogicalType::decode(redb_map_kind, logical_table_str) {
            Ok(logical) => Self::Decoded(Physical { record_id, logical }),
            Err(source) => Self::Scoped { record_id, source },
        }
    }
}

pub struct Physical {
    pub record_id: RecordIdentifier,
    pub logical: LogicalType,
}

impl Physical {
    const RECORD_ID_OPEN: &'static str = "<";
    const RECORD_ID_CLOSE: &'static str = ">";

    pub fn encode(&self) -> String {
        format!(
            "{}{}{}{}",
            Self::RECORD_ID_OPEN,
            self.record_id.encode(),
            Self::RECORD_ID_CLOSE,
            self.logical.encode()
        )
    }
}

pub enum LogicalType {
    Record(Record),
    Index(Index),
}

impl LogicalType {
    const RECORD_PREFIX: &'static str = "record:";
    const INDEX_PREFIX: &'static str = "index:";

    fn encode(&self) -> String {
        match self {
            LogicalType::Record(record) => format!("{}{}", Self::RECORD_PREFIX, record.encode()),
            LogicalType::Index(index) => format!("{}{}", Self::INDEX_PREFIX, index.encode()),
        }
    }

    /// Decodes logical_type_str into a `LogicalType` from either:
    /// `record:{unindexed_set|indexed_set:[{field}:{set|map},...]|map}`
    /// `index:{field}:{set|map}`
    fn decode(redb_map_kind: MapKind, logical_type_str: &str) -> Result<Self, PhysicalParseErr> {
        if let Some(record_str) = logical_type_str.strip_prefix(Self::RECORD_PREFIX) {
            let record_parse = Record::decode(record_str)?;
            match record_parse {
                Record::IndexedSet { .. } | Record::UnindexedSet => {
                    if redb_map_kind != MapKind::Set {
                        return Err(PhysicalParseErr::MapKindMismatch {
                            schema_map_kind: MapKind::Set,
                            redb_map_kind,
                        });
                    }
                }
                Record::Map => {
                    if redb_map_kind != MapKind::Map {
                        return Err(PhysicalParseErr::MapKindMismatch {
                            schema_map_kind: MapKind::Map,
                            redb_map_kind,
                        });
                    }
                }
            }
            Ok(LogicalType::Record(record_parse))
        } else if let Some(index_str) = logical_type_str.strip_prefix(Self::INDEX_PREFIX) {
            let index = Index::decode(index_str)?;
            match (redb_map_kind, &index) {
                (MapKind::Set, Index::Set(_)) => {}
                (MapKind::Map, Index::Map(_)) => {}
                (MapKind::Set, Index::Map(_)) => {
                    return Err(PhysicalParseErr::MapKindMismatch {
                        schema_map_kind: MapKind::Set,
                        redb_map_kind: MapKind::Map,
                    });
                }
                (MapKind::Map, Index::Set(_)) => {
                    return Err(PhysicalParseErr::MapKindMismatch {
                        schema_map_kind: MapKind::Map,
                        redb_map_kind: MapKind::Set,
                    });
                }
            }
            Ok(LogicalType::Index(index))
        } else {
            Err(PhysicalParseErr::InvalidLogicalType)
        }
    }
}

pub enum Record {
    IndexedSet { indexes: IndexSet },
    UnindexedSet,
    Map,
}

impl Record {
    const INDEX_MANIFEST_SEPARATOR: char = ':';
    const INDEX_MANIFEST_OPEN: char = '[';
    const INDEX_MANIFEST_CLOSE: char = ']';

    fn encode(&self) -> String {
        match self {
            Record::UnindexedSet => RecordKind::UNINDEXED_SET.to_owned(),
            Record::Map => RecordKind::MAP.to_owned(),
            Record::IndexedSet { indexes } => format!(
                "{}{}{}{}{}",
                RecordKind::INDEXED_SET,
                Self::INDEX_MANIFEST_SEPARATOR,
                Self::INDEX_MANIFEST_OPEN,
                indexes.encode(),
                Self::INDEX_MANIFEST_CLOSE
            ),
        }
    }

    /// Decodes a record as a set or a map from a record manifest:
    /// `unindexed_set|indexed_set:[{field}:{set|map},...]|map}`
    fn decode(record_str: &str) -> Result<Self, PhysicalParseErr> {
        let Some((record_kind_str, indexes_str)) =
            record_str.split_once(Self::INDEX_MANIFEST_SEPARATOR)
        else {
            return match RecordKind::decode(record_str) {
                Some(RecordKind::Map) => Ok(Self::Map),
                None => Err(PhysicalParseErr::InvalidRecordKind),
                Some(RecordKind::UnindexedSet) => Ok(Self::UnindexedSet),
                Some(RecordKind::IndexedSet) => Err(PhysicalParseErr::IndexedSetHasNoIndexes),
            };
        };
        match RecordKind::decode(record_kind_str) {
            Some(RecordKind::IndexedSet) => {}
            None => return Err(PhysicalParseErr::InvalidRecordKind),
            Some(other) => {
                return Err(PhysicalParseErr::RecordKindDoesNotSupportIndexes(other));
            }
        };

        if indexes_str.is_empty() {
            return Err(PhysicalParseErr::IndexedSetHasNoIndexes);
        }

        let Some(indexes_str) = indexes_str.strip_prefix(Self::INDEX_MANIFEST_OPEN) else {
            return Err(PhysicalParseErr::IndexManifestMissingPrefixOrSuffix);
        };

        let Some(indexes_str) = indexes_str.strip_suffix(Self::INDEX_MANIFEST_CLOSE) else {
            return Err(PhysicalParseErr::IndexManifestMissingPrefixOrSuffix);
        };

        if indexes_str.is_empty() {
            return Err(PhysicalParseErr::IndexedSetHasNoIndexes);
        }

        let indexes = IndexSet::decode(indexes_str)?;

        Ok(Self::IndexedSet { indexes })
    }
}

/// A non-empty collection of `Index`es, deduplicated by field and always
/// stored in one canonical order (ascending by field). This is the only
/// place "canonical order" is defined -- nothing else sorts or compares
/// fields, whether building one in code or parsing one from a manifest.
#[derive(Debug, PartialEq, Eq, Hash)]
pub struct IndexSet(Vec<Index>);

impl IndexSet {
    /// Builds an `IndexSet` from a record's declared indexes, sorting them
    /// into the same ascending-by-field canonical order `decode` requires a
    /// manifest to already be in.
    ///
    /// Declaring the same field twice is a programmer error, not malformed
    /// input, so it's a `debug_assert` rather than a parse error.
    pub fn new(mut indexes: Vec<Index>) -> Self {
        indexes.sort_by(|left, right| left.field().cmp(right.field()));

        debug_assert!(
            indexes
                .windows(2)
                .all(|pair| pair[0].field() != pair[1].field()),
            "declared indexes must not repeat a field"
        );

        Self(indexes)
    }

    /// Decodes an `IndexSet` from a manifest body, e.g. `age:set,name:map`.
    /// Unlike `new`, entries must *already* appear in ascending field order
    /// in the text -- that's what makes the encoded manifest canonical, so
    /// out-of-order input is a parse error rather than something we
    /// silently fix up.
    fn decode(indexes_str: &str) -> Result<Self, PhysicalParseErr> {
        let mut previous_field: Option<Field> = None;
        let mut indexes = Vec::new();

        for index_str in indexes_str.split(',') {
            let index = Index::decode(index_str)?;

            if let Some(previous_field) = previous_field.as_ref() {
                match previous_field.cmp(index.field()) {
                    core::cmp::Ordering::Less => {}
                    core::cmp::Ordering::Equal => {
                        return Err(PhysicalParseErr::IndexManifestDuplicate);
                    }
                    core::cmp::Ordering::Greater => {
                        return Err(PhysicalParseErr::IndexManifestOutOfOrder);
                    }
                }
            }

            previous_field = Some(index.field().clone());
            indexes.push(index);
        }

        debug_assert!(
            !indexes.is_empty(),
            "splitting a non-empty str on ',' always yields at least one item"
        );

        Ok(Self(indexes))
    }

    pub fn iter(&self) -> impl Iterator<Item = &Index> {
        self.0.iter()
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    fn encode(&self) -> String {
        self.0
            .iter()
            .map(Index::encode)
            .collect::<Vec<_>>()
            .join(",")
    }
}

impl<'a> IntoIterator for &'a IndexSet {
    type Item = &'a Index;
    type IntoIter = std::slice::Iter<'a, Index>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

#[derive(Debug, Eq, Hash, PartialEq)]
pub enum Index {
    Set(Field),
    Map(Field),
}

impl Index {
    const SEPARATOR: char = ':';

    fn encode(&self) -> String {
        match self {
            Index::Set(field) => format!("{}{}{}", field.encode(), Self::SEPARATOR, MapKind::SET),
            Index::Map(field) => format!("{}{}{}", field.encode(), Self::SEPARATOR, MapKind::MAP),
        }
    }

    /// Decodes index_str into an `Index` from:
    /// `{field}:{set|map}`
    fn decode(index_str: &str) -> Result<Self, PhysicalParseErr> {
        if index_str.is_empty() {
            return Err(PhysicalParseErr::EmptyIndexStr);
        }
        let Some((field, kind)) = index_str.split_once(Self::SEPARATOR) else {
            return Err(PhysicalParseErr::MissingIndexSep);
        };
        let field = Field::decode(field)?;

        match MapKind::decode(kind) {
            Some(MapKind::Set) => Ok(Index::Set(field)),
            Some(MapKind::Map) => Ok(Index::Map(field)),
            None => Err(PhysicalParseErr::InvalidIndexKind),
        }
    }

    pub fn field(&self) -> &Field {
        match self {
            Index::Set(field) => field,
            Index::Map(field) => field,
        }
    }

    pub fn map_kind(&self) -> MapKind {
        match self {
            Self::Set(_) => MapKind::Set,
            Self::Map(_) => MapKind::Map,
        }
    }
}
