use super::physical::*;
use super::*;
use std::collections::HashMap;

#[derive(Debug, thiserror::Error)]
pub enum PhysicalCatalogErr {
    #[error("failed to parse physical table '{table_name}': {source}")]
    PhysicalParse {
        table_name: String,
        #[source]
        source: PhysicalParseErr,
    },

    #[error("multiple record tables exist for record identifier {record_id:?}")]
    DuplicateRecord { record_id: RecordIdentifier },

    #[error("multiple index tables exist for record identifier {record_id:?} and field '{field}'")]
    DuplicateIndex {
        record_id: RecordIdentifier,
        field: String,
    },

    #[error(
        "record {record_id:?} declares index '{field}:{kind}', but its physical table does not exist"
    )]
    MissingIndex {
        record_id: RecordIdentifier,
        field: String,
        kind: &'static str,
    },

    #[error(
        "record {record_id:?} declares index '{field}' as '{declared_kind}', but its physical table is '{physical_kind}'"
    )]
    IndexKindMismatch {
        record_id: RecordIdentifier,
        field: String,
        declared_kind: &'static str,
        physical_kind: &'static str,
    },

    #[error("physical index '{field}:{kind}' is not declared by its record {record_id:?}")]
    IndexNotDeclared {
        record_id: RecordIdentifier,
        field: String,
        kind: &'static str,
    },

    #[error("physical index '{field}:{kind}' has no owning record table for {record_id:?}")]
    DanglingIndex {
        record_id: RecordIdentifier,
        field: String,
        kind: &'static str,
    },
}

/// A complete collection redb tables in the database.
/// Validated that for each indexed record, all specified index tables for it exist.
/// No dangling indexes exist.
/// no duplicate records, or duplicate indexes.
pub struct PhysicalCatalog {
    physicals: HashMap<RecordIdentifier, Physical>,
}

impl PhysicalCatalog {
    pub fn try_new(_physical_decodes: Vec<PhysicalDecode>) -> Result<Self, PhysicalCatalogErr> {
      
        let mut records: HashMap<RecordIdentifier, Record> = HashMap::new();
        let mut indexes: HashMap<RecordIdentifier, Vec<Index>> = HashMap::new();

        for physical in physicals_vec {
            let Physical { record_id, logical } = physical;

            match logical {
                LogicalType::Record(record) => {
                    if records.insert(record_id.clone(), record).is_some() {
                        return Err(PhysicalCatalogErr::DuplicateRecord { record_id });
                    }
                }
                LogicalType::Index(index) => {
                    let physical_indexes = indexes.entry(record_id.clone()).or_default();
                    if physical_indexes
                        .iter()
                        .any(|physical_index| physical_index.field() == index.field())
                    {
                        return Err(PhysicalCatalogErr::DuplicateIndex {
                            record_id,
                            field: index.field().0.clone(),
                        });
                    }
                    physical_indexes.push(index);
                }
            }
        }

        for (record_id, record) in &records {
            let mut physical_indexes = indexes
                .remove(record_id)
                .map_or_else(Vec::new, |indexes| indexes);

            match record {
                Record::IndexedSet {
                    indexes: declared_indexes,
                } => {
                    for declared_index in declared_indexes {
                        let Some(position) = physical_indexes.iter().position(|physical_index| {
                            physical_index.field() == declared_index.field()
                        }) else {
                            let kind = match declared_index {
                                Index::Set(_) => MapKind::SET,
                                Index::Map(_) => MapKind::MAP,
                            };

                            return Err(PhysicalCatalogErr::MissingIndex {
                                record_id: record_id.clone(),
                                field: declared_index.field().0.clone(),
                                kind,
                            });
                        };

                        let physical_index = physical_indexes.swap_remove(position);

                        if !matches!(
                            (declared_index, &physical_index),
                            (Index::Set(_), Index::Set(_)) | (Index::Map(_), Index::Map(_))
                        ) {
                            let declared_kind = match declared_index {
                                Index::Set(_) => MapKind::SET,
                                Index::Map(_) => MapKind::MAP,
                            };
                            let physical_kind = match &physical_index {
                                Index::Set(_) => MapKind::SET,
                                Index::Map(_) => MapKind::MAP,
                            };

                            return Err(PhysicalCatalogErr::IndexKindMismatch {
                                record_id: record_id.clone(),
                                field: declared_index.field().0.clone(),
                                declared_kind,
                                physical_kind,
                            });
                        }
                    }
                }
                Record::UnindexedSet | Record::Map => {}
            }

            if let Some(index) = physical_indexes.pop() {
                let kind = match &index {
                    Index::Set(_) => MapKind::SET,
                    Index::Map(_) => MapKind::MAP,
                };

                return Err(PhysicalCatalogErr::IndexNotDeclared {
                    record_id: record_id.clone(),
                    field: index.field().0.clone(),
                    kind,
                });
            }
        }

        for (record_id, dangling_indexes) in indexes {
            if let Some(index) = dangling_indexes.into_iter().next() {
                let kind = match &index {
                    Index::Set(_) => MapKind::SET,
                    Index::Map(_) => MapKind::MAP,
                };

                return Err(PhysicalCatalogErr::DanglingIndex {
                    record_id,
                    field: index.field().0.clone(),
                    kind,
                });
            }
        }

        let physicals = records
            .into_iter()
            .map(|(record_id, record)| {
                let physical = Physical {
                    record_id: record_id.clone(),
                    logical: LogicalType::Record(record),
                };

                (record_id, physical)
            })
            .collect();

        Ok(Self { physicals })
    }

    // need to push all names into a set and check for duplicates - even though technically I think it might be ok to have duplicates across the two table types, it would be impossible due to our encoding methods.
    // I *think* it can be a debug asset because dupes should be impossible.
    pub fn try_new_from_db(database: &redb::Database) -> Result<Self, PhysicalCatalogErr> {
        use redb::{MultimapTableHandle, ReadableDatabase, TableHandle};
        let read_transaction = database.begin_read().unwrap();

        let mut physical_decodes = Vec::new();

        let tables = read_transaction.list_tables().unwrap();

        for table in tables {
            let table_name = table.name();
            let physical_decode = PhysicalDecode::decode(MapKind::Set, table_name);
            physical_decodes.push(physical_decode);
        }

        let multimap_tables = read_transaction.list_multimap_tables().unwrap();

        for multimap_table in multimap_tables {
            let table_name = multimap_table.name();
            let physical_decode = PhysicalDecode::decode(MapKind::Map, table_name);
            physical_decodes.push(physical_decode);
        }

        Self::try_new(physical_decodes)
    }
    impl PhysicalCatalog {

 
}

}
