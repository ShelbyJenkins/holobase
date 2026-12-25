//! Holobase Contracts - Persistent logical schema identity
//! ========================================================
//!
//! Pins exact logical schemas and schema identities.

#![allow(dead_code)]

use core::{marker::PhantomData, num::NonZeroU8};
use holobase::{holobase, schema_id};

#[holobase]
struct EmptyNamed {}

#[holobase]
struct Composite {
    id: u64,
    #[holobase(payload)]
    cached_score: f32,
    path: String,
    pair: (u8,),
}

#[holobase]
enum Declared {
    Low,
    Critical(u64, String),
    High(Composite),
}

#[holobase(newtype)]
struct UserId(u64);

#[holobase(newtype)]
struct ExternalUserId(UserId);

#[holobase(newtype)]
struct ValueId {
    value: u64,
}

#[holobase]
struct RawFieldName {
    r#type: u8,
}

#[allow(non_camel_case_types)]
#[holobase]
enum RawVariantName {
    r#Type,
}

struct UnrelatedMarker;

#[holobase]
struct MarkerIdentity {
    value: u8,
    marker: PhantomData<UnrelatedMarker>,
}

#[holobase]
struct BoxedU8 {
    value: Box<u8>,
}

#[test]
fn types_have_exact_schema_ids() {
    for (actual, expected) in [
        (schema_id!(u8), "u8"),
        (schema_id!(bool), "bool"),
        (schema_id!(char), "char"),
        (schema_id!(String), "string"),
        (schema_id!(()), "unit"),
        (schema_id!(NonZeroU8), "nonzero_u8"),
        (schema_id!(Vec<u8>), "(u8)"),
        (schema_id!(Option<u8>), "?(u8)"),
        (schema_id!([u8; 4]), "(u8;4)"),
        (schema_id!(Box<u8>), "box(u8)"),
        (schema_id!(PhantomData<u8>), "phantom"),
        (schema_id!(Result<u8, i16>), "result(u8,i16)"),
        (schema_id!((u8,)), "(u8,)"),
        (schema_id!((u8, String)), "(u8,string)"),
        (schema_id!(EmptyNamed), "<>"),
        (
            schema_id!(Composite),
            "<(id:u64),(cached_score|f32),(path:string),(pair:(u8,))>",
        ),
        (
            schema_id!(Declared),
            concat!(
                "[Low:unit|Critical:(u64,string)|",
                "High:(<(id:u64),(cached_score|f32),(path:string),(pair:(u8,))>,)]"
            ),
        ),
        (schema_id!(UserId), "u64"),
        (schema_id!(ExternalUserId), "u64"),
        (schema_id!(ValueId), "u64"),
        (schema_id!(RawFieldName), "<(type:u8)>"),
        (schema_id!(RawVariantName), "[Type:unit]"),
        (schema_id!(MarkerIdentity), "<(value:u8),(marker:phantom)>"),
        (schema_id!(BoxedU8), "<(value:box(u8))>"),
    ] {
        assert_eq!(actual, expected);
    }
}
