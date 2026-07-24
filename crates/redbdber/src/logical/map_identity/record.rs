use super::*;

#[derive(Debug, thiserror::Error)]
pub enum RecordParseErr {
    #[error("map record cannot have indexes")]
    MapHasIndexes,

    #[error(
        "invalid physical table kind: only '{0}' or '{1}' are valid record kinds",
        super::SET_KEY,
        super::MAP_KEY
    )]
    InvalidPhysicalTableKind,

    #[error("failed to parse record set: {0}")]
    RecordSet(#[from] RecordSetParseErr),
}

pub enum RecordParse<'a> {
    Set(RecordSet<'a>),
    Map,
}

impl<'a> RecordParse<'a> {
    /// Decodes a record as a set or a map from a record manifest:
    /// `record:{set:[{field}:{set|map},...]|map}`
    pub fn decode(record_str: &'a str) -> Result<Self, RecordParseErr> {
        match RecordKindParse::decode(record_str)? {
            RecordKindParse::Set(indexes_str) => {
                let record = RecordSet::decode(&indexes_str)?;
                Ok(Self::Set(record))
            }
            RecordKindParse::Map => Ok(Self::Map),
        }
    }
}

enum RecordKindParse<'a> {
    Set(&'a str),
    Map,
}

impl<'a> RecordKindParse<'a> {
    fn decode(record_str: &'a str) -> Result<Self, RecordParseErr> {
        match record_str.split_once(':') {
            Some((kind, indexes)) => {
                if kind == SET_KEY {
                    Ok(Self::Set(indexes))
                } else if kind == MAP_KEY {
                    Err(RecordParseErr::MapHasIndexes)
                } else {
                    Err(RecordParseErr::InvalidPhysicalTableKind)
                }
            }
            None => {
                if record_str == MAP_KEY {
                    Ok(Self::Map)
                } else {
                    Err(RecordParseErr::InvalidPhysicalTableKind)
                }
            }
        }
    }
}
