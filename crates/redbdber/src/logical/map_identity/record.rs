/// <{name}:{version}>record:{single:[{field}:{single|multimap},...]|multimap}
pub enum RecordParse {
    Set(SetRecord),
    Map(MapRecord),
}

impl RecordParse {
    /// Decodes the portion of a record in the format of '{single:[{field}:{single|multimap},...]|multimap}'.
    fn decode(record_str: &str) -> Self {
        match RecordKindParse::decode(record_str) {
            RecordKindParse::Set(indexes_str) => {
                let record = SetRecord::new(physical_table_name, &indexes_str)?;
                Ok(Self::Set(record))
            }
            RecordKindParse::Map => {
                let record = MapRecord::new(physical_table_name)?;
                Ok(Self::Map(record))
            }
        }
    }
}

enum RecordKindParse {
    Set(String),
    Map,
}

impl RecordKindParse {
    const SINGLE: &str = "single";
    const MULTIMAP: &str = "multimap";

    fn decode(record_str: &str) -> Self {
        let (kind, indexes) = match record_str.split_once(':') {
            Some((kind, indexes)) => (kind, Some(indexes)),
            None => (record_str, None),
        };
        match kind {
            Self::SINGLE => {
                if let Some(indexes) = indexes {
                    Ok(Self::Set(indexes.to_owned()))
                } else {
                    todo!("required :[] at a min")
                }
            }
            Self::MULTIMAP => Ok(Self::Map),
            _ => todo!("invalid record kind"),
        }
    }
}
