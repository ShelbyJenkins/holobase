//! RedbDber Contracts - Persistent logical schema identity
//! ========================================================
//!
//! Pins exact logical schemas and schema identities.

#![allow(dead_code)]

use core::{
    marker::PhantomData,
    num::{
        NonZeroI8, NonZeroI16, NonZeroI32, NonZeroI64, NonZeroI128, NonZeroU8, NonZeroU16,
        NonZeroU32, NonZeroU64, NonZeroU128,
    },
};
use redbdber::{
    logical::{
        RkyvAdmitted, Schema, SchemaEntry, SchemaId, Storable,
        table::{TableDefinition, TableIdentity},
    },
    redbdber,
};

#[redbdber]
struct EmptyUnit;

#[redbdber]
struct EmptyNamed {}

#[redbdber]
struct EmptyTuple();

#[redbdber]
struct Positional(u8, String);

#[redbdber]
struct Composite {
    id: u64,
    #[redbdber(payload)]
    cached_score: f32,
    path: String,
    pair: (u8,),
}

#[redbdber]
struct ReorderedEvent {
    #[redbdber(1)]
    id: u64,
    #[redbdber(payload)]
    cached_display: String,
    #[redbdber(0)]
    created_at: u64,
}

#[redbdber]
struct ReorderedTuple(
    #[redbdber(1)] u64,
    #[redbdber(payload)] Vec<u8>,
    #[redbdber(0)] String,
);

#[redbdber]
struct FixedPointOrder {
    #[redbdber(0)]
    first: u64,
    #[redbdber(2)]
    second: u64,
    #[redbdber(1)]
    third: u64,
}

#[redbdber]
enum Declared {
    Low,
    Critical(u64, String, #[redbdber(payload)] f32),
    High {
        tenant: u64,
        deadline: u64,
        #[redbdber(payload)]
        data: Vec<u8>,
    },
}

#[redbdber]
enum RankedState {
    #[redbdber(2)]
    Low,
    #[redbdber(0)]
    Critical(
        #[redbdber(1)] u64,
        #[redbdber(0)] String,
        #[redbdber(payload)] f32,
    ),
    #[redbdber(1)]
    High {
        #[redbdber(1)]
        tenant: u64,
        #[redbdber(0)]
        deadline: u64,
        #[redbdber(payload)]
        data: Vec<u8>,
    },
}

#[redbdber]
struct DefaultOrder {
    first: u64,
    second: String,
}

#[redbdber]
struct ExplicitDefaultOrder {
    #[redbdber(0)]
    first: u64,
    #[redbdber(1)]
    second: String,
}

#[redbdber]
struct NonDefaultOrder {
    #[redbdber(1)]
    first: u64,
    #[redbdber(0)]
    second: String,
}

#[redbdber]
enum DefaultVariantOrder {
    Low,
    High,
}

#[redbdber]
enum ExplicitVariantOrder {
    #[redbdber(0)]
    Low,
    #[redbdber(1)]
    High,
}

#[redbdber]
enum DefaultVariantFieldOrder {
    Entry { first: u64, second: String },
}

#[redbdber]
enum ExplicitVariantFieldOrder {
    Entry {
        #[redbdber(0)]
        first: u64,
        #[redbdber(1)]
        second: String,
    },
}

#[redbdber]
struct DecimalOrder {
    #[redbdber(1)]
    first: u64,
    #[redbdber(0)]
    second: String,
}

#[redbdber]
struct HexadecimalOrder {
    #[redbdber(0x1)]
    first: u64,
    #[redbdber(0x0)]
    second: String,
}

#[redbdber]
struct OctalOrder {
    #[redbdber(0o1)]
    first: u64,
    #[redbdber(0o0)]
    second: String,
}

#[redbdber]
struct BinaryOrder {
    #[redbdber(0b1)]
    first: u64,
    #[redbdber(0b0)]
    second: String,
}

#[redbdber]
struct OrderedChild {
    #[redbdber(1)]
    first: u64,
    #[redbdber(0)]
    second: u64,
}

#[redbdber]
struct PayloadParent {
    #[redbdber(payload)]
    child: OrderedChild,
}

#[redbdber]
struct PayloadOnlyNamed {
    #[redbdber(payload)]
    value: f32,
}

#[redbdber]
struct ComparedOnlyNamed {
    value: f32,
}

#[redbdber]
struct PayloadOnlyTuple(#[redbdber(payload)] f32);

#[redbdber(newtype)]
struct UserId(u64);

#[redbdber(newtype)]
struct ExternalUserId(UserId);

#[redbdber(newtype)]
struct ValueId {
    value: u64,
}

mod first_nominal {
    use redbdber::redbdber;

    #[redbdber(newtype)]
    pub struct Id(pub u64);
}

mod second_nominal {
    use redbdber::redbdber;

    #[redbdber(newtype)]
    pub struct Id(pub u64);
}

mod nominal_reexport {
    pub use super::first_nominal::Id;
}

#[redbdber]
struct RawFieldName {
    r#type: u8,
}

#[allow(non_camel_case_types)]
#[redbdber]
enum RawVariantName {
    r#Type,
}

mod raw_nominal {
    use redbdber::redbdber;

    #[allow(non_camel_case_types)]
    #[redbdber(newtype)]
    pub struct r#type(pub u64);
}

struct UnrelatedMarkerA;
struct UnrelatedMarkerB;

#[redbdber]
struct MarkerIdentityA {
    value: u8,
    marker: PhantomData<UnrelatedMarkerA>,
}

#[redbdber]
struct MarkerIdentityB {
    value: u8,
    marker: PhantomData<UnrelatedMarkerB>,
}

#[redbdber]
struct InlineU8 {
    value: u8,
}

#[redbdber]
struct BoxedU8 {
    value: Box<u8>,
}

#[redbdber(newtype)]
struct RawByteBlob(Vec<u8>);

#[redbdber]
struct ArchivedByteBlob(Vec<u8>);

fn schema_id_of<T: Storable + ?Sized>() -> SchemaId {
    let definition = TableDefinition::<T, ()>::new(TableIdentity::new("schema_probe", 1));
    let type_name = definition.key_type_name();
    SchemaId::try_from_encoded(&type_name)
        .expect("generated type name uses a valid envelope")
        .expect("generated type name uses a schema identity")
}

#[test]
fn standalone_and_archived_schemas_share_one_concrete_type() {
    let _: &'static Schema = <u8 as Storable>::SCHEMA;
    let _: &'static Schema = <Vec<u8> as RkyvAdmitted>::SCHEMA;
}

#[test]
fn logical_schema_renderer_owns_the_persistent_grammar() {
    let cases = [
        (Schema::Leaf("unit"), "unit"),
        (Schema::Leaf("u8"), "u8"),
        (Schema::Sequence(&Schema::Leaf("u8")), "(u8)"),
        (Schema::Optional(&Schema::Leaf("u8")), "?(u8)"),
        (Schema::Array(4, &Schema::Leaf("u8")), "(u8;4)"),
        (Schema::Boxed(&Schema::Leaf("u8")), "box(u8)"),
        (
            Schema::Newtype("UserId", &Schema::Leaf("u64")),
            "!UserId(u64)",
        ),
        (
            Schema::Payload(&Schema::Sequence(&Schema::Leaf("u8"))),
            "payload((u8))",
        ),
        (Schema::Order(0, &Schema::Leaf("u64")), "order(0,u64)"),
        (
            Schema::Order(
                1,
                &Schema::Fields(&[SchemaEntry {
                    name: "id",
                    schema: &Schema::Leaf("u64"),
                }]),
            ),
            "order(1,<(id:u64)>)",
        ),
        (
            Schema::Order(
                2,
                &Schema::Tuple(&[
                    &Schema::Leaf("u8"),
                    &Schema::Payload(&Schema::Leaf("string")),
                ]),
            ),
            "order(2,(u8,payload(string)))",
        ),
        (Schema::Tuple(&[]), "()"),
        (Schema::Tuple(&[&Schema::Leaf("u8")]), "(u8,)"),
        (
            Schema::Tuple(&[
                &Schema::Leaf("u8"),
                &Schema::Payload(&Schema::Leaf("string")),
            ]),
            "(u8,payload(string))",
        ),
        (Schema::Fields(&[]), "<>"),
        (
            Schema::Fields(&[SchemaEntry {
                name: "id",
                schema: &Schema::Leaf("u64"),
            }]),
            "<(id:u64)>",
        ),
        (
            Schema::Fields(&[
                SchemaEntry {
                    name: "id",
                    schema: &Schema::Leaf("u64"),
                },
                SchemaEntry {
                    name: "cache",
                    schema: &Schema::Payload(&Schema::Leaf("string")),
                },
            ]),
            "<(id:u64),(cache:payload(string))>",
        ),
        (Schema::Variants(&[]), "[]"),
        (
            Schema::Variants(&[SchemaEntry {
                name: "None",
                schema: &Schema::Leaf("unit"),
            }]),
            "[None:unit]",
        ),
        (
            Schema::Variants(&[
                SchemaEntry {
                    name: "None",
                    schema: &Schema::Leaf("unit"),
                },
                SchemaEntry {
                    name: "Some",
                    schema: &Schema::Tuple(&[&Schema::Leaf("u8")]),
                },
            ]),
            "[None:unit|Some:(u8,)]",
        ),
    ];

    for (schema, expected) in cases {
        assert_eq!(schema.render(), expected);
    }
}

#[test]
fn invalid_schema_text_is_rejected_before_rendering() {
    let invalid = [
        Schema::Leaf(""),
        Schema::Leaf("box"),
        Schema::Leaf("box(u8)"),
        Schema::Leaf("u8,u8"),
        Schema::Sequence(&Schema::Leaf("")),
        Schema::Sequence(&Schema::Leaf("u8,u8")),
        Schema::Newtype("", &Schema::Leaf("u8")),
        Schema::Newtype("::Id", &Schema::Leaf("u8")),
        Schema::Newtype("domain::", &Schema::Leaf("u8")),
        Schema::Newtype("domain::::Id", &Schema::Leaf("u8")),
        Schema::Newtype("domain:Id", &Schema::Leaf("u8")),
        Schema::Newtype("domain::r#Id", &Schema::Leaf("u8")),
        Schema::Fields(&[SchemaEntry {
            name: "",
            schema: &Schema::Leaf("u8"),
        }]),
        Schema::Fields(&[SchemaEntry {
            name: "id:value",
            schema: &Schema::Leaf("u8"),
        }]),
        Schema::Variants(&[SchemaEntry {
            name: "r#Value",
            schema: &Schema::Leaf("unit"),
        }]),
    ];

    for schema in invalid {
        assert!(
            std::panic::catch_unwind(|| schema.render()).is_err(),
            "invalid schema rendered as a persistent identity: {schema:?}"
        );
    }

    assert_eq!(Schema::Boxed(&Schema::Leaf("u8")).render(), "box(u8)");
    assert_eq!(
        Schema::Tuple(&[&Schema::Leaf("u8"), &Schema::Leaf("u8")]).render(),
        "(u8,u8)"
    );
    assert_eq!(Schema::Tuple(&[]).render(), "()");
}

#[test]
fn native_and_container_schemas_use_the_persistent_grammar() {
    for (actual, expected) in [
        (<u8 as Storable>::SCHEMA.render(), "u8"),
        (<String as Storable>::SCHEMA.render(), "string"),
        (<[u8] as Storable>::SCHEMA.render(), "bytes"),
        (<Vec<u8> as Storable>::SCHEMA.render(), "bytes"),
        (<Vec<u8> as RkyvAdmitted>::SCHEMA.render(), "(u8)"),
        (<Option<u8> as RkyvAdmitted>::SCHEMA.render(), "?(u8)"),
        (<[u8; 4] as Storable>::SCHEMA.render(), "(u8;4)"),
        (<() as Storable>::SCHEMA.render(), "unit"),
        (<f32 as Storable>::SCHEMA.render(), "f32"),
        (<f64 as Storable>::SCHEMA.render(), "f64"),
        (
            <PhantomData<u8> as RkyvAdmitted>::SCHEMA.render(),
            "phantom",
        ),
        (<NonZeroU8 as Storable>::SCHEMA.render(), "nonzero_u8"),
        (<NonZeroU16 as Storable>::SCHEMA.render(), "nonzero_u16"),
        (<NonZeroU32 as Storable>::SCHEMA.render(), "nonzero_u32"),
        (<NonZeroU64 as Storable>::SCHEMA.render(), "nonzero_u64"),
        (<NonZeroU128 as Storable>::SCHEMA.render(), "nonzero_u128"),
        (<NonZeroI8 as Storable>::SCHEMA.render(), "nonzero_i8"),
        (<NonZeroI16 as Storable>::SCHEMA.render(), "nonzero_i16"),
        (<NonZeroI32 as Storable>::SCHEMA.render(), "nonzero_i32"),
        (<NonZeroI64 as Storable>::SCHEMA.render(), "nonzero_i64"),
        (<NonZeroI128 as Storable>::SCHEMA.render(), "nonzero_i128"),
        (
            <Result<u8, i16> as RkyvAdmitted>::SCHEMA.render(),
            "[Ok:(u8,)|Err:(i16,)]",
        ),
        (<Box<u8> as RkyvAdmitted>::SCHEMA.render(), "box(u8)"),
    ] {
        assert_eq!(actual, expected);
    }

    assert_eq!(<(u8,) as RkyvAdmitted>::SCHEMA.render(), "(u8,)");
    assert_eq!(schema_id_of::<[u8]>(), schema_id_of::<Vec<u8>>());
    assert_ne!(schema_id_of::<[u8]>(), schema_id_of::<[u8; 4]>());
    assert_eq!(schema_id_of::<String>(), schema_id_of::<str>());
    assert_eq!(
        <RawByteBlob as Storable>::SCHEMA.render(),
        "!contracts::identity::RawByteBlob(bytes)"
    );
    assert_eq!(<ArchivedByteBlob as Storable>::SCHEMA.render(), "((u8),)");
    assert_ne!(
        schema_id_of::<RawByteBlob>(),
        schema_id_of::<ArchivedByteBlob>()
    );
}

#[test]
fn phantom_parameters_are_erased_from_schema_identity() {
    assert_eq!(
        <PhantomData<UnrelatedMarkerA> as RkyvAdmitted>::SCHEMA.render(),
        "phantom"
    );
    assert_eq!(
        <PhantomData<UnrelatedMarkerB> as RkyvAdmitted>::SCHEMA.render(),
        "phantom"
    );
    assert_eq!(
        <MarkerIdentityA as Storable>::SCHEMA.render(),
        "<(value:u8),(marker:phantom)>"
    );
    assert_eq!(
        <MarkerIdentityA as Storable>::SCHEMA.render(),
        <MarkerIdentityB as Storable>::SCHEMA.render()
    );
    assert_eq!(
        schema_id_of::<MarkerIdentityA>(),
        schema_id_of::<MarkerIdentityB>()
    );
}

#[test]
fn boxed_occurrences_are_distinct_from_inline_and_nominal_wrappers() {
    assert_eq!(<InlineU8 as Storable>::SCHEMA.render(), "<(value:u8)>");
    assert_eq!(<BoxedU8 as Storable>::SCHEMA.render(), "<(value:box(u8))>");
    assert_ne!(schema_id_of::<InlineU8>(), schema_id_of::<BoxedU8>());
    assert_ne!(
        Schema::Boxed(&Schema::Leaf("u8")).render(),
        Schema::Newtype("Boxed", &Schema::Leaf("u8")).render()
    );
}

#[test]
fn derived_shapes_have_exact_logical_schemas() {
    for (actual, expected) in [
        (<EmptyUnit as Storable>::SCHEMA.render(), "<>"),
        (<EmptyNamed as Storable>::SCHEMA.render(), "<>"),
        (<EmptyTuple as Storable>::SCHEMA.render(), "()"),
        (<Positional as Storable>::SCHEMA.render(), "(u8,string)"),
        (
            <Composite as Storable>::SCHEMA.render(),
            "<(id:u64),(cached_score:payload(f32)),(path:string),(pair:(u8,))>",
        ),
        (
            <ReorderedEvent as Storable>::SCHEMA.render(),
            concat!(
                "<(id:order(1,u64)),(cached_display:payload(string)),",
                "(created_at:order(0,u64))>"
            ),
        ),
        (
            <ReorderedTuple as Storable>::SCHEMA.render(),
            "(order(1,u64),payload((u8)),order(0,string))",
        ),
        (
            <FixedPointOrder as Storable>::SCHEMA.render(),
            concat!(
                "<(first:order(0,u64)),(second:order(2,u64)),",
                "(third:order(1,u64))>"
            ),
        ),
        (
            <Declared as Storable>::SCHEMA.render(),
            concat!(
                "[Low:unit|Critical:(u64,string,payload(f32))|",
                "High:<(tenant:u64),(deadline:u64),(data:payload((u8)))>]"
            ),
        ),
        (
            <RankedState as Storable>::SCHEMA.render(),
            concat!(
                "[Low:order(2,unit)|Critical:order(0,(order(1,u64),",
                "order(0,string),payload(f32)))|High:order(1,<(tenant:order(1,u64)),",
                "(deadline:order(0,u64)),(data:payload((u8)))>)]"
            ),
        ),
        (
            <OrderedChild as Storable>::SCHEMA.render(),
            "<(first:order(1,u64)),(second:order(0,u64))>",
        ),
        (
            <PayloadParent as Storable>::SCHEMA.render(),
            concat!(
                "<(child:payload(<(first:order(1,u64)),",
                "(second:order(0,u64))>))>"
            ),
        ),
        (
            <PayloadOnlyNamed as Storable>::SCHEMA.render(),
            "<(value:payload(f32))>",
        ),
        (
            <PayloadOnlyTuple as Storable>::SCHEMA.render(),
            "(payload(f32),)",
        ),
    ] {
        assert_eq!(actual, expected);
    }
}

#[test]
fn explicit_default_positions_are_canonical_and_custom_positions_are_not() {
    assert_eq!(
        <DefaultOrder as Storable>::SCHEMA.render(),
        <ExplicitDefaultOrder as Storable>::SCHEMA.render()
    );
    assert_eq!(
        schema_id_of::<DefaultOrder>(),
        schema_id_of::<ExplicitDefaultOrder>()
    );

    assert_ne!(
        <DefaultOrder as Storable>::SCHEMA.render(),
        <NonDefaultOrder as Storable>::SCHEMA.render()
    );
    assert_ne!(
        schema_id_of::<DefaultOrder>(),
        schema_id_of::<NonDefaultOrder>()
    );

    assert_ne!(
        <ComparedOnlyNamed as Storable>::SCHEMA.render(),
        <PayloadOnlyNamed as Storable>::SCHEMA.render()
    );
    assert_eq!(
        <ComparedOnlyNamed as Storable>::SCHEMA.render(),
        "<(value:f32)>"
    );
    assert_eq!(
        <PayloadOnlyNamed as Storable>::SCHEMA.render(),
        "<(value:payload(f32))>"
    );
}

#[test]
fn enum_variant_and_field_groups_canonicalize_independently() {
    assert_eq!(
        <DefaultVariantOrder as Storable>::SCHEMA.render(),
        <ExplicitVariantOrder as Storable>::SCHEMA.render()
    );
    assert_eq!(
        schema_id_of::<DefaultVariantOrder>(),
        schema_id_of::<ExplicitVariantOrder>()
    );

    assert_eq!(
        <DefaultVariantFieldOrder as Storable>::SCHEMA.render(),
        <ExplicitVariantFieldOrder as Storable>::SCHEMA.render()
    );
    assert_eq!(
        schema_id_of::<DefaultVariantFieldOrder>(),
        schema_id_of::<ExplicitVariantFieldOrder>()
    );
}

#[test]
fn position_radices_canonicalize_to_decimal_ranks() {
    let expected = "<(first:order(1,u64)),(second:order(0,string))>";

    for actual in [
        <DecimalOrder as Storable>::SCHEMA.render(),
        <HexadecimalOrder as Storable>::SCHEMA.render(),
        <OctalOrder as Storable>::SCHEMA.render(),
        <BinaryOrder as Storable>::SCHEMA.render(),
    ] {
        assert_eq!(actual, expected);
    }

    let decimal = schema_id_of::<DecimalOrder>();
    assert_eq!(decimal, schema_id_of::<HexadecimalOrder>());
    assert_eq!(decimal, schema_id_of::<OctalOrder>());
    assert_eq!(decimal, schema_id_of::<BinaryOrder>());
}

#[test]
fn newtypes_are_nominal_in_the_unified_schema() {
    assert_eq!(
        <UserId as Storable>::SCHEMA.render(),
        "!contracts::identity::UserId(u64)"
    );
    assert_eq!(
        <ExternalUserId as Storable>::SCHEMA.render(),
        concat!(
            "!contracts::identity::ExternalUserId(",
            "!contracts::identity::UserId(u64))"
        )
    );
    assert_eq!(
        <ValueId as Storable>::SCHEMA.render(),
        "!contracts::identity::ValueId(u64)"
    );
    assert_eq!(
        <first_nominal::Id as Storable>::SCHEMA.render(),
        "!contracts::identity::first_nominal::Id(u64)"
    );
    assert_eq!(
        <second_nominal::Id as Storable>::SCHEMA.render(),
        "!contracts::identity::second_nominal::Id(u64)"
    );
    assert_ne!(
        schema_id_of::<first_nominal::Id>(),
        schema_id_of::<second_nominal::Id>()
    );
    assert_eq!(
        schema_id_of::<first_nominal::Id>(),
        schema_id_of::<nominal_reexport::Id>()
    );
    assert_eq!(
        <raw_nominal::r#type as Storable>::SCHEMA.render(),
        "!contracts::identity::raw_nominal::type(u64)"
    );
}

#[test]
fn raw_identifiers_are_normalized_in_structural_schemas() {
    assert_eq!(<RawFieldName as Storable>::SCHEMA.render(), "<(type:u8)>");
    assert_eq!(<RawVariantName as Storable>::SCHEMA.render(), "[Type:unit]");
}

#[test]
fn table_definitions_use_the_schema_identity() {
    let composite = concat!(
        "{SCHEMA_ID:<(id:u64),(cached_score:payload(f32)),",
        "(path:string),(pair:(u8,))>}"
    );
    let composite_definition =
        TableDefinition::<Composite, ()>::new(TableIdentity::new("composite", 1));
    let value_id_definition =
        TableDefinition::<ValueId, ()>::new(TableIdentity::new("value_id", 1));

    assert_eq!(composite_definition.key_type_name(), composite);
    assert_eq!(
        value_id_definition.key_type_name(),
        "{SCHEMA_ID:!contracts::identity::ValueId(u64)}"
    );
}

#[test]
fn schema_id_requires_one_canonical_envelope() {
    let schema = SchemaId::new("logical:shape".to_owned());

    assert_eq!(schema.encoded(), "{SCHEMA_ID:logical:shape}");
    assert_eq!(
        SchemaId::try_from_encoded("{SCHEMA_ID:logical:shape}").unwrap(),
        Some(schema.clone())
    );
    assert_eq!(
        SchemaId::try_from_encoded("{LEGACY_ID:legacy}").unwrap(),
        None
    );

    for payload in ["", "{", "}", "before{after", "before}after"] {
        assert!(std::panic::catch_unwind(|| SchemaId::new(payload.to_owned())).is_err());
    }

    for type_name in [
        "",
        "plain",
        "{}",
        "{:payload}",
        "{MISSING_DELIMITER}",
        "{EMPTY_PAYLOAD:}",
        "prefix{SCHEMA_ID:u8}",
        "{SCHEMA_ID:u8}suffix",
        "{SCHEMA_ID:u8",
        "{{SCHEMA_ID:u8}}",
        "{SCHEMA_ID:u8}{SCHEMA_ID:string}",
        "{SCHEMA_ID:u8}{FUTURE_ID:value}",
    ] {
        assert!(
            SchemaId::try_from_encoded(type_name).is_err(),
            "SchemaId accepted malformed type name {type_name:?}"
        );
    }
}
