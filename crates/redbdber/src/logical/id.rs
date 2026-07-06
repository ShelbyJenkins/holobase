use crate::logical::{orderable::OrderId, storable::StorageId};

pub(crate) enum Identifier {
    Storabable(StorageId),
    Orderable {
        storage_id: StorageId,
        order_id: OrderId,
    },
}

impl Identifier {
    pub(crate) fn try_from_storable_type_name(type_name: &str) -> Self {
        debug_assert!(
            !type_name.is_empty() && type_name.contains('{') && type_name.contains('}'),
            "This exists to prove that the type name should never be empty and that it must contain '{{', or '}}'."
        );

        let mut storage_id = None;
        let mut rest = type_name;

        while let Some(start) = rest.find('{') {
            rest = &rest[start + 1..];

            let Some(end) = rest.find('}') else {
                panic!("type name contains an unclosed id segment");
            };

            let value = &rest[..end];

            if let Some(id) = StorageId::try_from_encoded(value) {
                if storage_id.is_some() {
                    panic!("storable type name contains an extra storage id segment");
                }

                storage_id = Some(id);
            } else if OrderId::try_from_encoded(value).is_some() {
                panic!("storable type name contains an order id segment");
            } else {
                panic!("type name contains an unknown id segment: {value}");
            }

            rest = &rest[end + 1..];
        }

        Self::Storabable(storage_id.expect("storable type name must contain a storage id segment"))
    }

    pub(crate) fn try_from_orderable_type_name(type_name: &str) -> Self {
        debug_assert!(
            !type_name.is_empty() && type_name.contains('{') && type_name.contains('}'),
            "This exists to prove that the type name should never be empty and that it must contain '{{', or '}}'."
        );

        let mut storage_id = None;
        let mut order_id = None;
        let mut rest = type_name;

        while let Some(start) = rest.find('{') {
            rest = &rest[start + 1..];

            let Some(end) = rest.find('}') else {
                panic!("type name contains an unclosed id segment");
            };

            let value = &rest[..end];

            if let Some(id) = StorageId::try_from_encoded(value) {
                if storage_id.is_some() {
                    panic!("orderable type name contains an extra storage id segment");
                }

                storage_id = Some(id);
            } else if let Some(id) = OrderId::try_from_encoded(value) {
                if order_id.is_some() {
                    panic!("orderable type name contains an extra order id segment");
                }

                order_id = Some(id);
            } else {
                panic!("type name contains an unknown id segment: {value}");
            }

            rest = &rest[end + 1..];
        }

        Self::Orderable {
            storage_id: storage_id.expect("orderable type name must contain a storage id segment"),
            order_id: order_id.expect("orderable type name must contain an order id segment"),
        }
    }

    pub(crate) fn encoded(&self) -> String {
        match self {
            Identifier::Storabable(storage_id) => {
                format!("{{{}}}", storage_id.encoded())
            }
            Identifier::Orderable {
                storage_id,
                order_id,
            } => {
                format!("{{{}}}{{{}}}", storage_id.encoded(), order_id.encoded())
            }
        }
    }
}
