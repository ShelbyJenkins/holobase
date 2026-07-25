// turn index field ordering into a const function to be used for const sorting and runtime validation
use super::*;

#[derive(Debug, thiserror::Error)]
pub enum RecordSetParseErr {
    #[error("index manifest is missing its '[' prefix")]
    MissingPrefix,

    #[error("index manifest is missing its ']' suffix")]
    MissingSuffix,

    #[error("failed to parse index: {0}")]
    IndexParse(#[from] IndexParseErr),

    #[error("index fields must be sorted")]
    OutOfOrderIndex,

    #[error("index field is declared more than once")]
    DuplicateIndex,
}

#[derive(Debug, Eq, PartialEq)]
pub struct RecordSet<'a> {
    indexes_str: &'a str,
    indexes: Option<Vec<Index<'a>>>,
}

impl<'a> RecordSet<'a> {
    /// Decodes the index manifest portion of a record:
    /// `[{field}:{set|map},...]|map}`
    pub fn decode(indexes_str: &'a str) -> Result<Self, RecordSetParseErr> {
        let Some(indexes_str) = indexes_str.strip_prefix('[') else {
            return Err(RecordSetParseErr::MissingPrefix);
        };

        let Some(indexes_str) = indexes_str.strip_suffix(']') else {
            return Err(RecordSetParseErr::MissingSuffix);
        };

        if indexes_str.is_empty() {
            return Ok(Self {
                indexes_str,
                indexes: None,
            });
        }

        let mut previous_field: Option<IndexField<'a>> = None;
        let mut indexes = Vec::new();

        for index_str in indexes_str.split(',') {
            let index = Index::decode(index_str)?;

            if let Some(previous_field) = previous_field {
                match previous_field.cmp(&index.field) {
                    core::cmp::Ordering::Less => {}
                    core::cmp::Ordering::Equal => {
                        return Err(RecordSetParseErr::DuplicateIndex);
                    }
                    core::cmp::Ordering::Greater => {
                        return Err(RecordSetParseErr::OutOfOrderIndex);
                    }
                }
            }

            previous_field = Some(index.field);
            indexes.push(index);
        }

        debug_assert!(
            !indexes.is_empty(),
            "proves that a Some result is always non-empty"
        );

        Ok(Self {
            indexes_str,
            indexes: Some(indexes),
        })
    }
}

#[derive(Debug, thiserror::Error)]
pub enum RecordSetReconciliationErr {
    #[error("a declared record set table does not exist in the existing physical tables")]
    ExistingRecordNotDeclared,

    #[error("multiple existing physical tables exist for the same declared record set: {}", .0.iter().map(|r| r.to_string()).collect::<Vec<_>>().join(", "))]
    DuplicateExistingRecords(std::collections::BTreeSet<String>),

    #[error(
        "the declared and existing generated index manifest strings do not match: declared='{declared}' existing='{existing}'"
    )]
    IndexesStrMismatch { declared: String, existing: String },

    #[error("duplicate indexes exist on disk: {0}")]
    DuplicateOnDiskIndexes(IndexSetOwned),

    #[error("corresponding on disk indexes for the following declared indexes do not exist: {0}")]
    MissingOnDiskIndexes(IndexSetOwned),

    #[error("on disk indexes are not declared: {0}")]
    OnDiskIndexNotDeclared(IndexSetOwned),

    #[error(
        "the index for field '{field}' was declared as '{declared:?}' but the existing index is '{existing:?}'"
    )]
    IndexKindMismatch {
        field: String,
        declared: IndexKind,
        existing: IndexKind,
    },
}

pub struct DeclaredRecordSet<'a> {
    indexes_str: &'a str,
    declared_indexes: Option<Vec<Index<'a>>>,
    existing_records: Option<Vec<RecordSet<'a>>>,
    existing_indexes: Option<Vec<Index<'a>>>,
}

impl<'a> DeclaredRecordSet<'a> {
    pub fn insert_record(&mut self, record: RecordSet<'a>) {
        if let Some(existing_records) = &mut self.existing_records {
            existing_records.push(record);
        } else {
            self.existing_records = Some(vec![record]);
        }
    }

    pub fn insert_index(&mut self, existing: Index<'a>) {
        if let Some(existing_indexes) = &mut self.existing_indexes {
            existing_indexes.push(existing);
        } else {
            self.existing_indexes = Some(vec![existing]);
        }
    }

    pub fn reconcile(&self) -> Option<Vec<RecordSetReconciliationErr>> {
        let mut errs = Vec::new();

        if let Err(err) = self.reconcile_record() {
            errs.push(err);
        }

        if let Some(index_errs) = self.reconcile_indexes() {
            debug_assert!(
                !index_errs.is_empty(),
                "proves that a Some result is always non-empty"
            );
            errs.extend(index_errs);
        }

        (!errs.is_empty()).then_some(errs)
    }

    fn reconcile_record(&self) -> Result<(), RecordSetReconciliationErr> {
        let Some(existing_records) = &self.existing_records else {
            return Err(RecordSetReconciliationErr::ExistingRecordNotDeclared);
        };

        if existing_records.len() > 1 {
            return Err(RecordSetReconciliationErr::DuplicateExistingRecords(
                existing_records
                    .iter()
                    .map(|r| r.indexes_str.to_string())
                    .collect::<std::collections::BTreeSet<String>>(),
            ));
        }
        let only = existing_records
            .first()
            .expect("there should be at least one record in the existing records");
        if only.indexes_str != self.indexes_str {
            return Err(RecordSetReconciliationErr::IndexesStrMismatch {
                declared: self.indexes_str.to_string(),
                existing: only.indexes_str.to_string(),
            });
        }

        Ok(())
    }

    fn reconcile_indexes(&self) -> Option<Vec<RecordSetReconciliationErr>> {
        let Some(existing) = &self.existing_indexes else {
            if let Some(declared) = &self.declared_indexes {
                debug_assert!(
                    !declared.is_empty(),
                    "proves that a Some result is always non-empty"
                );
                return Some(vec![RecordSetReconciliationErr::MissingOnDiskIndexes(
                    IndexSetOwned::from_refs(declared.iter()),
                )]);
            } else {
                return None;
            }
        };
        debug_assert!(
            !existing.is_empty(),
            "proves that a Some result is always non-empty"
        );
        let mut errs = Vec::new();

        let mut seen = std::collections::HashSet::<&str>::with_capacity(existing.len());
        let mut duplicates = Vec::new();

        for index in existing {
            if !seen.insert(index.field.0) {
                duplicates.push(index);
            }
        }

        if !duplicates.is_empty() {
            errs.push(RecordSetReconciliationErr::DuplicateOnDiskIndexes(
                IndexSetOwned::from_refs(duplicates),
            ));
        }

        let Some(declared) = &self.declared_indexes else {
            if !existing.is_empty() {
                errs.push(RecordSetReconciliationErr::OnDiskIndexNotDeclared(
                    IndexSetOwned::from_refs(existing.iter()),
                ));
            }

            return (!errs.is_empty()).then_some(errs);
        };
        debug_assert!(
            !declared.is_empty(),
            "proves that a Some result is always non-empty"
        );

        #[cfg(debug_assertions)]
        {
            let mut seen = std::collections::HashSet::with_capacity(declared.len());

            for index in declared {
                debug_assert!(
                    seen.insert(index.field.0),
                    "duplicate declared index field reached reconciliation: '{}'",
                    index.field.0,
                );
            }
        }

        let declared_by_field = declared
            .iter()
            .map(|index| (index.field.0, index))
            .collect::<std::collections::HashMap<_, _>>();

        let mut undeclared = Vec::new();

        for existing_index in existing {
            let field = existing_index.field.0;

            let Some(declared_index) = declared_by_field.get(field) else {
                undeclared.push(existing_index);
                continue;
            };

            if existing_index.kind != declared_index.kind {
                errs.push(RecordSetReconciliationErr::IndexKindMismatch {
                    field: field.to_owned(),
                    declared: declared_index.kind,
                    existing: existing_index.kind,
                });
            }
        }

        if !undeclared.is_empty() {
            errs.push(RecordSetReconciliationErr::OnDiskIndexNotDeclared(
                IndexSetOwned::from_refs(undeclared),
            ));
        }

        let missing = declared
            .iter()
            .filter(|index| !seen.contains(index.field.0))
            .collect::<Vec<_>>();

        if !missing.is_empty() {
            errs.push(RecordSetReconciliationErr::MissingOnDiskIndexes(
                IndexSetOwned::from_refs(missing),
            ));
        }

        (!errs.is_empty()).then_some(errs)
    }
}

/// This exists to simplify error reporting.
#[derive(Debug)]
pub struct IndexSetOwned(std::collections::BTreeSet<(String, IndexKind)>);

impl IndexSetOwned {
    pub fn from_refs<'a, 'b: 'a>(refs: impl IntoIterator<Item = &'a Index<'b>>) -> Self {
        let mut set = std::collections::BTreeSet::new();

        for index in refs {
            set.insert((index.field.0.to_owned(), index.kind));
        }

        Self(set)
    }
}

impl core::fmt::Display for IndexSetOwned {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let mut indexes = self.0.iter();

        if let Some((field, kind)) = indexes.next() {
            write!(formatter, "{field}:{kind}")?;
        }

        for (field, kind) in indexes {
            write!(formatter, ",{field}:{kind}")?;
        }

        Ok(())
    }
}
