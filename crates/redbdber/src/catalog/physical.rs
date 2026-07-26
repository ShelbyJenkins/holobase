use super::*;
use std::collections::HashSet;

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
    IndexField(#[from] IndexFieldErr),

    #[error(
        "invalid physical table kind: only '{0}' or '{1}' are valid record kinds",
        MapKind::SET,
        MapKind::MAP
    )]
    InvalidIndexKind,
}
pub(super) enum PhysicalDecode {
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
    pub(super) fn decode(redb_map_kind: MapKind, physical_table_name_str: &str) -> Self {
        match Physical::decode(redb_map_kind, physical_table_name_str) {
            Ok(physical) => Self::Decoded(physical),
            Err(source) => {
                let record_id = physical_table_name_str
                    .strip_prefix(Physical::RECORD_ID_OPEN)
                    .and_then(|rest| {
                        rest.split_once(Physical::RECORD_ID_CLOSE)
                            .map(|(record_id, _)| record_id)
                    })
                    .and_then(|record_id| RecordIdentifier::decode(record_id).ok());

                let Some(record_id) = record_id else {
                    return Self::Unscoped {
                        physical_table_name: physical_table_name_str.to_owned(),
                        source,
                    };
                };

                Self::Scoped { record_id, source }
            }
        }
    }
}

pub(super) struct Physical {
    pub(super) record_id: RecordIdentifier,
    pub(super) logical: LogicalType,
}

impl Physical {
    const RECORD_ID_OPEN: &'static str = "<";
    const RECORD_ID_CLOSE: &'static str = ">";

    /// Decodes a `PhysicalTableName` string into a `Physical` from:
    /// `<{name}:{version}>record:{unindexed_set|indexed_set:[{field}:{set|map},...]|map}`
    pub(super) fn decode(
        redb_map_kind: MapKind,
        physical_table_name_str: &str,
    ) -> Result<Self, PhysicalParseErr> {
        if physical_table_name_str.is_empty() {
            return Err(PhysicalParseErr::PhysicalTableNameEmpty);
        }
        let Some(rest) = physical_table_name_str.strip_prefix(Self::RECORD_ID_OPEN) else {
            return Err(PhysicalParseErr::RecordIdDelimter);
        };

        let Some((id, logical_table_str)) = rest.split_once(Self::RECORD_ID_CLOSE) else {
            return Err(PhysicalParseErr::RecordIdDelimter);
        };

        let record_id = RecordIdentifier::decode(id)?;

        let logical = LogicalType::decode(redb_map_kind, logical_table_str)?;

        Ok(Self { record_id, logical })
    }
}

pub(super) enum LogicalType {
    Record(Record),
    Index(Index),
}

impl LogicalType {
    const RECORD_PREFIX: &'static str = "record:";
    const INDEX_PREFIX: &'static str = "index:";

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

pub(super) enum Record {
    IndexedSet { indexes: HashSet<Index> },
    UnindexedSet,
    Map,
}

impl Record {
    const INDEX_MANIFEST_SEPARATOR: char = ':';
    const INDEX_MANIFEST_OPEN: char = '[';
    const INDEX_MANIFEST_CLOSE: char = ']';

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

        let mut previous_field: Option<IndexField> = None;
        let mut indexes = HashSet::new();

        for index_str in indexes_str.split(',') {
            let index = Index::decode(index_str)?;
            if let Some(previous_field) = previous_field.as_ref() {
                match previous_field.cmp(&index.field()) {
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
            indexes.insert(index);
        }

        debug_assert!(
            !indexes.is_empty(),
            "proves that a Some result is always non-empty"
        );

        Ok(Self::IndexedSet { indexes })
    }
}

#[derive(Eq, Hash, PartialEq)]
pub(super) enum Index {
    Set(IndexField),
    Map(IndexField),
}

impl Index {
    const SEPARATOR: char = ':';

    /// Decodes index_str into an `Index` from:
    /// `{field}:{set|map}`
    fn decode(index_str: &str) -> Result<Self, PhysicalParseErr> {
        if index_str.is_empty() {
            return Err(PhysicalParseErr::EmptyIndexStr);
        }
        let Some((field, kind)) = index_str.split_once(Self::SEPARATOR) else {
            return Err(PhysicalParseErr::MissingIndexSep);
        };
        let field = IndexField::decode(field)?;

        match MapKind::decode(kind) {
            Some(MapKind::Set) => Ok(Index::Set(field)),
            Some(MapKind::Map) => Ok(Index::Map(field)),
            None => Err(PhysicalParseErr::InvalidIndexKind),
        }
    }

    pub(super) fn field(&self) -> &IndexField {
        match self {
            Index::Set(field) => field,
            Index::Map(field) => field,
        }
    }
}
