//! Holotype Contracts - Valid macro expansion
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
use holotype::holotype;

#[holotype]
struct Parent(u64);

mod domain {
    use holotype::holotype;

    #[holotype]
    pub struct Imported(u64);

    pub type Alias = Imported;
}

mod nested {
    use super::domain::Alias as ImportedAlias;
    use holotype::holotype;

    #[holotype]
    struct Local(u64);

    #[holotype]
    struct ConcretePaths {
        local: self::Local,
        parent: super::Parent,
        imported: ImportedAlias,
    }
}

#[holotype(admitted)]
struct AdmissionOnly {
    value: u64,
}

#[holotype]
struct PayloadProjection {
    first: u8,
    #[holotype(payload)]
    cached: AdmissionOnly,
    second: u16,
}

#[holotype]
struct ExplicitDefaultOrder {
    #[holotype(0)]
    first: u64,
    #[holotype(1)]
    second: String,
}

#[holotype]
struct CustomOrder {
    #[holotype(1)]
    first: u64,
    #[holotype(0)]
    second: String,
}

#[holotype]
struct PositionedPayloadProjection {
    #[holotype(1)]
    first: u8,
    #[holotype(payload)]
    cached: AdmissionOnly,
    #[holotype(0)]
    second: u16,
}

#[holotype]
enum RankedVariants {
    #[holotype(2)]
    Low,
    #[holotype(0)]
    Critical,
    #[holotype(1)]
    High,
}

#[holotype]
enum IndependentlyPositionedVariantFields {
    Tuple(#[holotype(1)] u64, #[holotype(0)] String),
    Named {
        #[holotype(1)]
        first: u64,
        #[holotype(0)]
        second: String,
    },
}

#[holotype]
struct PositionedTuple(
    #[holotype(1)] u64,
    #[holotype(payload)] AdmissionOnly,
    #[holotype(0)] String,
);

#[holotype]
struct RadixPositions {
    #[holotype(0x3)]
    hexadecimal: u8,
    #[holotype(0o2)]
    octal: u8,
    #[holotype(0b01)]
    binary: u8,
    #[holotype(0)]
    decimal: u8,
}

#[holotype]
struct NumericHelper(#[holotype(0)] u64);

#[holotype(newtype)]
struct Transparent(u64);

#[holotype]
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

#[holotype]
struct ParticipatingResult {
    value: Result<u8, i16>,
}

#[holotype]
enum ParticipatingResultPayload {
    Value(Result<u16, i32>),
}

#[holotype]
struct NestedResults {
    tuple: (Result<u8, i16>,),
    optional: Option<Result<u8, i16>>,
    vector: Vec<Result<u8, i16>>,
    array: [Result<u8, i16>; 2],
}

#[holotype]
struct AdmissionOnlyResultPayload {
    id: u8,
    #[holotype(payload)]
    cached: Result<AdmissionOnly, AdmissionOnly>,
}

#[holotype]
struct ParticipatingBox {
    value: Box<u16>,
}

#[holotype]
enum ParticipatingBoxPayload {
    Value(Box<u32>),
}

struct UnrelatedMarker;

#[holotype]
struct UnrelatedMarkerField {
    id: u8,
    marker: PhantomData<UnrelatedMarker>,
}

#[holotype]
struct SelfMarker {
    marker: PhantomData<Self>,
}

trait AssociatedMarker {
    type Marker;
}

#[holotype]
struct QualifiedSelfMarker {
    marker: PhantomData<<Self as AssociatedMarker>::Marker>,
}

impl AssociatedMarker for QualifiedSelfMarker {
    type Marker = u8;
}

trait AssociatedLength {
    const LENGTH: usize;
}

#[holotype]
struct ConstSelfMarker {
    bytes: [u8; Self::LENGTH],
}

impl AssociatedLength for ConstSelfMarker {
    const LENGTH: usize = 2;
}

type __Field0 = u64;

#[holotype]
struct ShortStructAliasCollision {
    field: __Field0,
}

type __Variant0Field0 = u64;

#[holotype]
enum ShortEnumAliasCollision {
    Value(__Variant0Field0),
}

#[holotype]
enum Archived {
    Value(u64),
}

#[allow(non_snake_case)]
mod __holotype_archived_ord_Collision {}

#[allow(non_camel_case_types)]
type __holotype_archived_ord_Collision_Field0 = ();

#[holotype]
struct Collision(u64);

fn function_local_types_compile() {
    #[holotype]
    struct LocalStruct {
        id: u64,
    }

    #[holotype]
    enum LocalEnum {
        Empty,
        Value(u64),
    }

    let _ = LocalStruct { id: 1 };
    let _ = LocalEnum::Empty;
}
