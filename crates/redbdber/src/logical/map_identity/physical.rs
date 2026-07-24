use super::*;

#[derive(Debug, thiserror::Error)]
pub enum PhysicalTableParseErr {
    #[error("physical_table_name_str cannot be empty")]
    Empty,

    #[error(
        "physical_table_name_str is missing a record identifier open '{0}' or closing '{1}' delimiter",
        PhysicalTable::RECORD_ID_OPEN,
        PhysicalTable::RECORD_ID_CLOSE
    )]
    RecordIdDelimter,

    #[error("invalid record identifier: {0}")]
    RecordId(#[from] RecordIdParseErr),

    #[error("invalid logical table type")]
    LogicalTableType,

    #[error("invalid record parse: {0}")]
    RecordParse(#[from] RecordParseErr),

    #[error("invalid index: {0}")]
    Index(#[from] IndexParseErr),
}

pub struct PhysicalTable<'a> {
    pub physical_table_name_str: &'a str,
    pub record_id: RecordIdentifier<'a>,
    pub table: LogicalTableType<'a>,
}

impl<'a> PhysicalTable<'a> {
    const RECORD_ID_OPEN: &'static str = "<";
    const RECORD_ID_CLOSE: &'static str = ">";

    pub fn decode(physical_table_name_str: &'a str) -> Result<Self, PhysicalTableParseErr> {
        if physical_table_name_str.is_empty() {
            return Err(PhysicalTableParseErr::Empty);
        }

        let Some(rest) = physical_table_name_str.strip_prefix(Self::RECORD_ID_OPEN) else {
            return Err(PhysicalTableParseErr::RecordIdDelimter);
        };

        let Some((id, logical_table_str)) = rest.split_once(Self::RECORD_ID_CLOSE) else {
            return Err(PhysicalTableParseErr::RecordIdDelimter);
        };

        let record_id = RecordIdentifier::decode(id)?;

        let table = LogicalTableType::decode(logical_table_str)?;

        Ok(Self {
            physical_table_name_str,
            record_id,
            table,
        })
    }
}

pub enum LogicalTableType<'a> {
    Record(RecordParse<'a>),
    Index(IndexRef<'a>),
}

impl<'a> LogicalTableType<'a> {
    const RECORD_PREFIX: &'static str = "record:";
    const INDEX_PREFIX: &'static str = "index:";

    fn decode(logical_table_str: &'a str) -> Result<Self, PhysicalTableParseErr> {
        if let Some(rest) = logical_table_str.strip_prefix(Self::RECORD_PREFIX) {
            let record_parse = RecordParse::decode(rest)?;
            Ok(LogicalTableType::Record(record_parse))
        } else if let Some(rest) = logical_table_str.strip_prefix(Self::INDEX_PREFIX) {
            let index = IndexRef::decode(rest)?;
            Ok(LogicalTableType::Index(index))
        } else {
            Err(PhysicalTableParseErr::LogicalTableType)
        }
    }
}
