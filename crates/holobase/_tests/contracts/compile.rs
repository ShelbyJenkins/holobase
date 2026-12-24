//! Holobase Contracts - Valid macro expansion
//! =============================================
//!
//! Compiles unified macro resolution and accepted helper syntax under denied warnings.

#![allow(dead_code)]

use core::{
    marker::PhantomData,
    num::{
        NonZeroI8, NonZeroI16, NonZeroI32, NonZeroI64, NonZeroI128, NonZeroU8, NonZeroU16,
        NonZeroU32, NonZeroU64, NonZeroU128,
    },
};
use holobase::holobase;

#[holobase]
struct Parent(u64);

mod domain {
    use holobase::holobase;

    #[holobase]
    pub struct Imported(u64);

    pub type Alias = Imported;
}

mod nested {
    use super::domain::Alias as ImportedAlias;
    use holobase::holobase;

    #[holobase]
    struct Local(u64);

    #[holobase]
    struct ConcretePaths {
        local: self::Local,
        parent: super::Parent,
        imported: ImportedAlias,
    }
}

#[holobase(admitted)]
struct AdmissionOnly {
    value: u64,
}

#[holobase]
struct PayloadProjection {
    first: u8,
    #[holobase(payload)]
    cached: AdmissionOnly,
    second: u16,
}

#[holobase]
struct ExplicitDefaultOrder {
    #[holobase(0)]
    first: u64,
    #[holobase(1)]
    second: String,
}

#[holobase]
struct CustomOrder {
    #[holobase(1)]
    first: u64,
    #[holobase(0)]
    second: String,
}

#[holobase]
struct PositionedPayloadProjection {
    #[holobase(1)]
    first: u8,
    #[holobase(payload)]
    cached: AdmissionOnly,
    #[holobase(0)]
    second: u16,
}

#[holobase]
enum RankedVariants {
    #[holobase(2)]
    Low,
    #[holobase(0)]
    Critical,
    #[holobase(1)]
    High,
}

#[holobase]
enum IndependentlyPositionedVariantFields {
    Tuple(#[holobase(1)] u64, #[holobase(0)] String),
    Named {
        #[holobase(1)]
        first: u64,
        #[holobase(0)]
        second: String,
    },
}

#[holobase]
struct PositionedTuple(
    #[holobase(1)] u64,
    #[holobase(payload)] AdmissionOnly,
    #[holobase(0)] String,
);

#[holobase]
struct RadixPositions {
    #[holobase(0x3)]
    hexadecimal: u8,
    #[holobase(0o2)]
    octal: u8,
    #[holobase(0b01)]
    binary: u8,
    #[holobase(0)]
    decimal: u8,
}

#[holobase]
struct NumericHelper(#[holobase(0)] u64);

#[holobase(newtype)]
struct Transparent(u64);

#[holobase]
struct NonZeroContainers {
    unsigned_byte: NonZeroU8,
    signed_byte: NonZeroI8,
    pair: (NonZeroU16, NonZeroI16),
    optional_unsigned: Option<NonZeroU32>,
    optional_signed: Option<NonZeroI32>,
    result: Result<NonZeroU64, NonZeroI64>,
    vector: Vec<NonZeroU128>,
    array: [NonZeroI128; 2],
}

#[holobase]
struct ParticipatingResult {
    value: Result<u8, i16>,
}

#[holobase]
enum ParticipatingResultPayload {
    Value(Result<u16, i32>),
}

#[holobase]
struct NestedResults {
    tuple: (Result<u8, i16>,),
    optional: Option<Result<u8, i16>>,
    vector: Vec<Result<u8, i16>>,
    array: [Result<u8, i16>; 2],
}

#[holobase]
struct AdmissionOnlyResultPayload {
    id: u8,
    #[holobase(payload)]
    cached: Result<AdmissionOnly, AdmissionOnly>,
}

#[holobase]
struct ParticipatingBox {
    value: Box<u16>,
}

#[holobase]
enum ParticipatingBoxPayload {
    Value(Box<u32>),
}

struct UnrelatedMarker;

#[holobase]
struct UnrelatedMarkerField {
    id: u8,
    marker: PhantomData<UnrelatedMarker>,
}

#[holobase]
struct SelfMarker {
    marker: PhantomData<Self>,
}

trait AssociatedMarker {
    type Marker;
}

#[holobase]
struct QualifiedSelfMarker {
    marker: PhantomData<<Self as AssociatedMarker>::Marker>,
}

impl AssociatedMarker for QualifiedSelfMarker {
    type Marker = u8;
}

trait AssociatedLength {
    const LENGTH: usize;
}

#[holobase]
struct ConstSelfMarker {
    bytes: [u8; Self::LENGTH],
}

impl AssociatedLength for ConstSelfMarker {
    const LENGTH: usize = 2;
}

type __Field0 = u64;

#[holobase]
struct ShortStructAliasCollision {
    field: __Field0,
}

type __Variant0Field0 = u64;

#[holobase]
enum ShortEnumAliasCollision {
    Value(__Variant0Field0),
}

#[holobase]
enum Archived {
    Value(u64),
}

#[allow(non_snake_case)]
mod __holobase_archived_ord_Collision {}

#[allow(non_camel_case_types)]
type __holobase_archived_ord_Collision_Field0 = ();

#[holobase]
struct Collision(u64);

fn function_local_types_compile() {
    #[holobase]
    struct LocalStruct {
        id: u64,
    }

    #[holobase]
    enum LocalEnum {
        Empty,
        Value(u64),
    }

    let _ = LocalStruct { id: 1 };
    let _ = LocalEnum::Empty;
}
