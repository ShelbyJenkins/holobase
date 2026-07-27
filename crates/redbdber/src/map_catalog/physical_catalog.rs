use super::*;

/// A single problem found for one record identifier while validating the
/// physical tables that claim to belong to it. The record identifier is the
/// key under which the error is stored in `PhysicalCatalogErrors::scoped`.
#[derive(Debug)]
pub enum ScopedPhysicalErr {
    /// The record identifier parsed, but the logical portion of the table
    /// name did not.
    LogicalParse(PhysicalParseErr),

    /// More than one physical record table exists for this record identifier.
    /// The first record encountered is retained for further validation.
    DuplicateRecord,

    /// More than one physical index table exists for the same field.
    DuplicateIndex { field: Field },

    /// The record declares this index, but no matching physical table exists.
    MissingIndex { field: Field, kind: MapKind },

    /// The record and physical index table disagree about the index kind.
    IndexKindMismatch {
        field: Field,
        declared_kind: MapKind,
        physical_kind: MapKind,
    },

    /// A physical index table exists, but the record does not declare it.
    IndexNotDeclared { field: Field, kind: MapKind },

    /// A physical index table exists without an owning record table.
    DanglingIndex { field: Field, kind: MapKind },
}

/// A table whose name failed to parse before a record identifier could be
/// recovered from it.
#[derive(Debug)]
pub struct UnscopedPhysicalErr {
    pub table_name: String,
    pub source: PhysicalParseErr,
}

/// Every problem found while validating a set of physical tables, grouped by
/// record identifier whenever one could be recovered.
#[derive(Debug, Default)]
pub struct PhysicalCatalogErrors {
    pub unscoped: Vec<UnscopedPhysicalErr>,
    pub scoped: std::collections::BTreeMap<RecordIdentifier, Vec<ScopedPhysicalErr>>,
}

impl PhysicalCatalogErrors {
    fn is_empty(&self) -> bool {
        self.unscoped.is_empty() && self.scoped.is_empty()
    }

    fn push_unscoped(&mut self, table_name: String, source: PhysicalParseErr) {
        self.unscoped
            .push(UnscopedPhysicalErr { table_name, source });
    }

    fn push_scoped(&mut self, record_id: RecordIdentifier, err: ScopedPhysicalErr) {
        self.scoped.entry(record_id).or_default().push(err);
    }
}

/// Records confirmed individually consistent: parsed cleanly, not duplicated,
/// and, if indexed, every declared index has one matching physical table of
/// the matching kind.
pub struct PhysicalRecords {
    physicals: std::collections::HashMap<RecordIdentifier, Physical>,
}

impl PhysicalRecords {
    pub fn get(&self, record_id: &RecordIdentifier) -> Option<&Physical> {
        self.physicals.get(record_id)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&RecordIdentifier, &Physical)> {
        self.physicals.iter()
    }

    pub fn len(&self) -> usize {
        self.physicals.len()
    }
}

/// A validated catalog of physical tables. An invalid catalog contains the
/// complete validation report and every record identifier that had no scoped
/// validation errors.
pub enum PhysicalCatalog {
    Valid(PhysicalRecords),
    Invalid {
        errors: PhysicalCatalogErrors,
        valid: PhysicalRecords,
    },
}

impl PhysicalCatalog {
    pub fn from_db(database: &redb::Database) -> Self {
        use redb::{MultimapTableHandle, ReadableDatabase, TableHandle};

        let read_transaction = database.begin_read().unwrap();
        let mut physical_decodes = Vec::new();

        let tables = read_transaction.list_tables().unwrap();

        for table in tables {
            physical_decodes.push(PhysicalDecode::decode(MapKind::Set, table.name()));
        }

        let multimap_tables = read_transaction.list_multimap_tables().unwrap();

        for multimap_table in multimap_tables {
            physical_decodes.push(PhysicalDecode::decode(MapKind::Map, multimap_table.name()));
        }

        Self::new(physical_decodes)
    }

    fn new(physical_decodes: Vec<PhysicalDecode>) -> Self {
        let mut errors = PhysicalCatalogErrors::default();
        let mut records = std::collections::HashMap::<RecordIdentifier, Record>::new();
        let mut indexes = std::collections::HashMap::<RecordIdentifier, Vec<Index>>::new();

        for physical_decode in physical_decodes {
            match physical_decode {
                PhysicalDecode::Decoded(Physical { record_id, logical }) => match logical {
                    LogicalType::Record(record) => {
                        if records.contains_key(&record_id) {
                            errors.push_scoped(record_id, ScopedPhysicalErr::DuplicateRecord);
                        } else {
                            records.insert(record_id, record);
                        }
                    }
                    LogicalType::Index(index) => {
                        let physical_indexes = indexes.entry(record_id.clone()).or_default();

                        if physical_indexes
                            .iter()
                            .any(|existing| existing.field() == index.field())
                        {
                            errors.push_scoped(
                                record_id,
                                ScopedPhysicalErr::DuplicateIndex {
                                    field: index.field().clone(),
                                },
                            );
                        } else {
                            physical_indexes.push(index);
                        }
                    }
                },
                PhysicalDecode::Scoped { record_id, source } => {
                    errors.push_scoped(record_id, ScopedPhysicalErr::LogicalParse(source));
                }
                PhysicalDecode::Unscoped {
                    physical_table_name,
                    source,
                } => {
                    errors.push_unscoped(physical_table_name, source);
                }
            }
        }

        for (record_id, record) in &records {
            let mut physical_indexes = indexes.remove(record_id).unwrap_or_default();

            if let Record::IndexedSet {
                indexes: declared_indexes,
            } = record
            {
                for declared_index in declared_indexes {
                    let Some(position) = physical_indexes.iter().position(|physical_index| {
                        physical_index.field() == declared_index.field()
                    }) else {
                        let kind = match declared_index {
                            Index::Set(_) => MapKind::Set,
                            Index::Map(_) => MapKind::Map,
                        };

                        errors.push_scoped(
                            record_id.clone(),
                            ScopedPhysicalErr::MissingIndex {
                                field: declared_index.field().clone(),
                                kind,
                            },
                        );
                        continue;
                    };

                    let physical_index = physical_indexes.swap_remove(position);

                    if !matches!(
                        (declared_index, &physical_index),
                        (Index::Set(_), Index::Set(_)) | (Index::Map(_), Index::Map(_))
                    ) {
                        let declared_kind = match declared_index {
                            Index::Set(_) => MapKind::Set,
                            Index::Map(_) => MapKind::Map,
                        };
                        let physical_kind = match &physical_index {
                            Index::Set(_) => MapKind::Set,
                            Index::Map(_) => MapKind::Map,
                        };

                        errors.push_scoped(
                            record_id.clone(),
                            ScopedPhysicalErr::IndexKindMismatch {
                                field: declared_index.field().clone(),
                                declared_kind,
                                physical_kind,
                            },
                        );
                    }
                }
            }

            for leftover in physical_indexes {
                let kind = match &leftover {
                    Index::Set(_) => MapKind::Set,
                    Index::Map(_) => MapKind::Map,
                };

                errors.push_scoped(
                    record_id.clone(),
                    ScopedPhysicalErr::IndexNotDeclared {
                        field: leftover.field().clone(),
                        kind,
                    },
                );
            }
        }

        for (record_id, dangling_indexes) in indexes {
            for dangling in dangling_indexes {
                let kind = match &dangling {
                    Index::Set(_) => MapKind::Set,
                    Index::Map(_) => MapKind::Map,
                };

                errors.push_scoped(
                    record_id.clone(),
                    ScopedPhysicalErr::DanglingIndex {
                        field: dangling.field().clone(),
                        kind,
                    },
                );
            }
        }

        let valid = {
            let physicals = records
                .into_iter()
                .filter(|(record_id, _)| !errors.scoped.contains_key(record_id))
                .map(|(record_id, record)| {
                    let physical = Physical {
                        record_id: record_id.clone(),
                        logical: LogicalType::Record(record),
                    };

                    (record_id, physical)
                })
                .collect();

            PhysicalRecords { physicals }
        };

        if errors.is_empty() {
            Self::Valid(valid)
        } else {
            errors
                .unscoped
                .sort_by(|left, right| left.table_name.cmp(&right.table_name));

            Self::Invalid { errors, valid }
        }
    }
}
