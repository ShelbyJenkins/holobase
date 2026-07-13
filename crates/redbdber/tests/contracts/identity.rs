//! RedbDber Contracts - Persistent identity
//! ===========================================
//!
//! Pins exact storage, ordering, and physical table identities.

#![allow(dead_code)]

use redbdber::logical::{
    KeyBytes, OrderId, OrderSchema, Orderable, RkyvAdmitted, Storable, StorageId, StorageSchema,
    ValueBytes,
    table::{TableDefinition, TableIdentity},
};

#[redbdber::key]
struct EmptyUnit;

#[redbdber::key]
struct EmptyNamed {}

#[redbdber::key]
struct EmptyTuple();

#[redbdber::key]
struct Positional(u8, String);

#[redbdber::key]
struct Composite {
    #[redbdber(2)]
    id: u64,
    #[redbdber(payload)]
    cached_score: f32,
    #[redbdber(0, desc)]
    path: String,
    #[redbdber(1)]
    pair: (u8,),
}

#[redbdber::key]
enum Ranked {
    #[redbdber(2)]
    Low,
    #[redbdber(0)]
    Critical(
        #[redbdber(1)] u64,
        #[redbdber(0, desc)] String,
        #[redbdber(payload)] f32,
    ),
    #[redbdber(1)]
    High {
        #[redbdber(1)]
        tenant: u64,
        #[redbdber(0, desc)]
        deadline: u64,
        #[redbdber(payload)]
        data: Vec<u8>,
    },
}

#[redbdber::key]
struct PayloadOnlyNamed {
    #[redbdber(payload)]
    value: f32,
}

#[redbdber::key]
struct PayloadOnlyTuple(#[redbdber(payload)] f32);

#[redbdber::key(newtype)]
struct UserId(u64);

#[redbdber::key(newtype)]
struct ExternalUserId(UserId);

#[redbdber::value(newtype)]
struct ValueId {
    value: u64,
}

const RECORDS: TableDefinition<Composite, ValueId> =
    TableDefinition::new(TableIdentity::new("records", 3));

#[test]
fn native_and_container_identities_use_the_persistent_grammar() {
    for (actual, expected) in [
        (<u8 as Storable>::STORAGE_SCHEMA.render(), "u8"),
        (<String as Storable>::STORAGE_SCHEMA.render(), "string"),
        (<Vec<u8> as RkyvAdmitted>::SCHEMA.render(), "(u8)"),
        (<Option<u8> as RkyvAdmitted>::SCHEMA.render(), "?(u8)"),
        (<[u8; 4] as Storable>::STORAGE_SCHEMA.render(), "(u8;4)"),
        (<() as Storable>::STORAGE_SCHEMA.render(), "unit"),
        (<u8 as Orderable>::ORDER_SCHEMA.render(), "u8"),
        (<String as Orderable>::ORDER_SCHEMA.render(), "str"),
        (<Vec<u8> as Orderable>::ORDER_SCHEMA.render(), "(u8)"),
        (<Option<u8> as Orderable>::ORDER_SCHEMA.render(), "?(u8)"),
        (<[u8; 4] as Orderable>::ORDER_SCHEMA.render(), "(u8)"),
        (<() as Orderable>::ORDER_SCHEMA.render(), "unit"),
    ] {
        assert_eq!(actual, expected);
    }

    assert_eq!(<(u8,) as RkyvAdmitted>::SCHEMA.render(), "(u8,)");
    assert_eq!(<(u8,) as Orderable>::ORDER_SCHEMA.render(), "(u8,)");
}

#[test]
fn derived_shapes_have_exact_storage_and_ordering_identities() {
    for (storage, order, expected_storage, expected_order) in [
        (
            EmptyUnit::STORAGE_SCHEMA.render(),
            EmptyUnit::ORDER_SCHEMA.render(),
            "<>",
            "<>",
        ),
        (
            EmptyNamed::STORAGE_SCHEMA.render(),
            EmptyNamed::ORDER_SCHEMA.render(),
            "<>",
            "<>",
        ),
        (
            EmptyTuple::STORAGE_SCHEMA.render(),
            EmptyTuple::ORDER_SCHEMA.render(),
            "()",
            "()",
        ),
        (
            Positional::STORAGE_SCHEMA.render(),
            Positional::ORDER_SCHEMA.render(),
            "(u8,string)",
            "(u8,str)",
        ),
        (
            Composite::STORAGE_SCHEMA.render(),
            Composite::ORDER_SCHEMA.render(),
            "<(id:u64),(cached_score:f32),(path:string),(pair:(u8,))>",
            "<(path:~(str)),(pair:(u8,)),(id:u64)>",
        ),
        (
            Ranked::STORAGE_SCHEMA.render(),
            Ranked::ORDER_SCHEMA.render(),
            "[Low:unit|Critical:(u64,string,f32)|High:<(tenant:u64),(deadline:u64),(data:(u8))>]",
            "[Critical:(1:~(str),0:u64)|High:<(deadline:~(u64)),(tenant:u64)>|Low:unit]",
        ),
    ] {
        assert_eq!(storage, expected_storage);
        assert_eq!(order, expected_order);
    }

    assert_eq!(PayloadOnlyNamed::ORDER_SCHEMA.render(), "<>");
    assert_eq!(PayloadOnlyTuple::ORDER_SCHEMA.render(), "()");
    assert_eq!(OrderSchema::Variants(&[]).render(), "[]");

    let distinct_empty_forms = [
        PayloadOnlyNamed::ORDER_SCHEMA.render(),
        PayloadOnlyTuple::ORDER_SCHEMA.render(),
        OrderSchema::Variants(&[]).render(),
        <() as Orderable>::ORDER_SCHEMA.render(),
    ];

    for (index, left) in distinct_empty_forms.iter().enumerate() {
        for right in &distinct_empty_forms[index + 1..] {
            assert_ne!(left, right);
        }
    }
}

#[test]
fn newtypes_are_nominal_for_storage_and_delegate_ordering() {
    assert_eq!(UserId::STORAGE_SCHEMA.render(), "!UserId(u64)");
    assert_eq!(
        ExternalUserId::STORAGE_SCHEMA.render(),
        "!ExternalUserId(!UserId(u64))"
    );
    assert_eq!(ValueId::STORAGE_SCHEMA.render(), "!ValueId(u64)");
    assert_eq!(UserId::ORDER_SCHEMA.render(), "u64");
    assert_eq!(ExternalUserId::ORDER_SCHEMA.render(), "u64");
}

#[test]
fn redb_type_names_combine_the_authoritative_identity_segments() {
    assert_eq!(
        <KeyBytes<Composite> as redb::Value>::type_name().name(),
        concat!(
            "{STORAGE_ID:<(id:u64),(cached_score:f32),(path:string),(pair:(u8,))>}",
            "{ORDER_ID:<(path:~(str)),(pair:(u8,)),(id:u64)>}"
        )
    );
    assert_eq!(
        <ValueBytes<ValueId> as redb::Value>::type_name().name(),
        "{STORAGE_ID:!ValueId(u64)}"
    );
    assert_eq!(
        RECORDS.key_type_name(),
        concat!(
            "{STORAGE_ID:<(id:u64),(cached_score:f32),(path:string),(pair:(u8,))>}",
            "{ORDER_ID:<(path:~(str)),(pair:(u8,)),(id:u64)>}"
        )
    );
    assert_eq!(RECORDS.value_type_name(), "{STORAGE_ID:!ValueId(u64)}");
}

#[test]
fn table_identity_exposes_stable_logical_and_physical_names() {
    let identity = TableIdentity::new("events", u64::MAX);

    assert_eq!(identity.name(), "events");
    assert_eq!(identity.version(), u64::MAX);
    assert_eq!(identity.physical_name(), "events:v18446744073709551615");
}

#[test]
fn id_envelopes_accept_complete_names_and_reject_invalid_framing() {
    let storage = StorageId::new("storage-shape".to_owned());
    let order = OrderId::new("order-shape".to_owned());

    assert_eq!(storage.encoded(), "{STORAGE_ID:storage-shape}");
    assert_eq!(order.encoded(), "{ORDER_ID:order-shape}");

    for type_name in [
        "{STORAGE_ID:storage-shape}{ORDER_ID:order-shape}",
        "{ORDER_ID:order-shape}{STORAGE_ID:storage-shape}",
        concat!(
            "{FUTURE_ID:alpha}",
            "{STORAGE_ID:storage-shape}",
            "{AUXILIARY_ID:beta:gamma}",
            "{ORDER_ID:order-shape}",
        ),
    ] {
        assert_eq!(
            StorageId::try_from_encoded(type_name),
            Some(storage.clone())
        );
        assert_eq!(OrderId::try_from_encoded(type_name), Some(order.clone()));
    }

    assert_eq!(StorageId::try_from_encoded("{ORDER_ID:order-shape}"), None);
    assert_eq!(
        OrderId::try_from_encoded("{STORAGE_ID:storage-shape}"),
        None
    );

    for payload in ["", "{", "}", "before{after", "before}after"] {
        assert!(std::panic::catch_unwind(|| StorageId::new(payload.to_owned())).is_err());
        assert!(std::panic::catch_unwind(|| OrderId::new(payload.to_owned())).is_err());
    }

    for type_name in [
        "",
        "plain",
        "{}",
        "{:payload}",
        "{MISSING_DELIMITER}",
        "{EMPTY_PAYLOAD:}",
        "prefix{STORAGE_ID:u8}",
        "{STORAGE_ID:u8}suffix",
        "{STORAGE_ID:u8",
        "{{STORAGE_ID:u8}}",
        "{STORAGE_ID:u8}{ORDER_ID:}",
    ] {
        assert!(
            std::panic::catch_unwind(|| StorageId::try_from_encoded(type_name)).is_err(),
            "StorageId accepted malformed type name {type_name:?}"
        );
        assert!(
            std::panic::catch_unwind(|| OrderId::try_from_encoded(type_name)).is_err(),
            "OrderId accepted malformed type name {type_name:?}"
        );
    }

    assert!(
        std::panic::catch_unwind(|| {
            StorageId::try_from_encoded("{STORAGE_ID:u8}{STORAGE_ID:string}")
        })
        .is_err()
    );
    assert!(
        std::panic::catch_unwind(|| { OrderId::try_from_encoded("{ORDER_ID:u8}{ORDER_ID:str}") })
            .is_err()
    );

    assert_eq!(StorageSchema::Variants(&[]).render(), "[]");
}
