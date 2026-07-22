struct SetRecord {
    indexes: Option<HashSet<Index>>,
}

impl SetRecord {
    /// Creates a new `SetRecord` instance by parsing '[{field}:{single|multimap},...]'
    fn decode(indexes_str: &str) -> Self {
        let Some(indexes) = Self::index_iter(indexes_str) else {
            return Self { indexes: None };
        };
        let mut previous_field: Option<IndexField> = None;
        let mut index_set = HashSet::new();
        for index_str in indexes {
            let index = Index::new(index_str)?;

            if let Some(previous_field) = previous_field {
                if previous_field > index.field {
                    todo!("indexes out of order err")
                }
            }
            // check for dupes as well
            // well, we check for field dupes... still need to fail if field is the same no matter the kind
            index_set.insert(index);

            previous_field = Some(index.field);
        }
        Self {
            indexes: Some(index_set),
        }
    }

    fn index_iter(indexes_str: &str) -> Option<impl Iterator<Item = &str>> {
        let Some(indexes_str) = indexes_str.strip_prefix('[') else {
            todo!("starts with [")
        };

        let Some(indexes_str) = indexes_str.strip_suffix(']') else {
            todo!("ends with ]")
        };

        if indexes_str.is_empty() {
            None
        } else {
            Some(indexes_str.split(','))
        }
    }
}
