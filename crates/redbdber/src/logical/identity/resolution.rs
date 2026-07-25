// reconcile errs
// declared but does not exist errs:
//   - no matching record id's found
//   - matching id's found but missing an index that was declared
//   - matching id's found for indexes but missing the owning record

#[derive(Debug, thiserror::Error)]
pub enum ReconciliationErr {
    #[error("an existing index does not match any declared indexes: {field}:{kind:?}")]
    ExistingNotDeclared { field: String, kind: IndexKind },
}

struct ResolutionRecords {
    declared_records: HashMap<RecordIdentifier, DeclaredRecord>,
}

impl ResolutionRecords {
    // errs:
    // - no matching record id's found
    fn reconcile(&mut self, physical: PhysicalTable) {
        if let Some(declared_record) = self.records.get_mut(&physical.record_id) {
        } else {
            todo!("handle the case where the physical record does not match any declared record");
        }
    }
}

struct DeclaredRecord {
    physical_table_name_str: String,
    record_id: RecordIdentifier,
    record: DeclaredLogicalTableType,
}

impl DeclaredRecord {
    // errs:
    // - id's match but logical table type does not match
    // - if both are sets AND records physical table name str must match
    fn reconcile(&mut self, physical: PhysicalTable) -> Result<(), ReconcileErr> {}
}

enum DeclaredLogicalTableType {
    Set(DeclaredRecordSet),
    Map,
}
