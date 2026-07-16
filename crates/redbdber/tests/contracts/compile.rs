//! RedbDber Contracts - Valid macro expansion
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
use redbdber::{__private::rkyv, redbdber};

#[redbdber]
struct Parent(u64);

mod domain {
    use redbdber::redbdber;

    #[redbdber]
    pub struct Imported(u64);

    pub type Alias = Imported;
}

mod nested {
    use super::domain::Alias as ImportedAlias;
    use redbdber::redbdber;

    #[redbdber]
    struct Local(u64);

    #[redbdber]
    struct ConcretePaths {
        local: self::Local,
        parent: super::Parent,
        imported: ImportedAlias,
    }
}

#[derive(rkyv::Archive, rkyv::Serialize, rkyv::Deserialize, redbdber::RkyvAdmitted)]
struct AdmissionOnly {
    value: u64,
}

#[redbdber]
struct PayloadProjection {
    first: u8,
    #[redbdber(payload)]
    cached: AdmissionOnly,
    second: u16,
}

#[redbdber]
struct ExplicitDefaultOrder {
    #[redbdber(0)]
    first: u64,
    #[redbdber(1)]
    second: String,
}

#[redbdber]
struct CustomOrder {
    #[redbdber(1)]
    first: u64,
    #[redbdber(0)]
    second: String,
}

#[redbdber]
struct PositionedPayloadProjection {
    #[redbdber(1)]
    first: u8,
    #[redbdber(payload)]
    cached: AdmissionOnly,
    #[redbdber(0)]
    second: u16,
}

#[redbdber]
enum RankedVariants {
    #[redbdber(2)]
    Low,
    #[redbdber(0)]
    Critical,
    #[redbdber(1)]
    High,
}

#[redbdber]
enum IndependentlyPositionedVariantFields {
    Tuple(#[redbdber(1)] u64, #[redbdber(0)] String),
    Named {
        #[redbdber(1)]
        first: u64,
        #[redbdber(0)]
        second: String,
    },
}

#[redbdber]
struct PositionedTuple(
    #[redbdber(1)] u64,
    #[redbdber(payload)] AdmissionOnly,
    #[redbdber(0)] String,
);

#[redbdber]
struct RadixPositions {
    #[redbdber(0x3)]
    hexadecimal: u8,
    #[redbdber(0o2)]
    octal: u8,
    #[redbdber(0b01)]
    binary: u8,
    #[redbdber(0)]
    decimal: u8,
}

#[redbdber]
struct NumericHelper(#[redbdber(0)] u64);

#[redbdber(newtype)]
struct Transparent(u64);

#[redbdber]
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

#[redbdber]
struct ParticipatingResult {
    value: Result<u8, i16>,
}

#[redbdber]
enum ParticipatingResultPayload {
    Value(Result<u16, i32>),
}

#[redbdber]
struct NestedResults {
    tuple: (Result<u8, i16>,),
    optional: Option<Result<u8, i16>>,
    vector: Vec<Result<u8, i16>>,
    array: [Result<u8, i16>; 2],
}

#[redbdber]
struct AdmissionOnlyResultPayload {
    id: u8,
    #[redbdber(payload)]
    cached: Result<AdmissionOnly, AdmissionOnly>,
}

#[redbdber]
struct ParticipatingBox {
    value: Box<u16>,
}

#[redbdber]
enum ParticipatingBoxPayload {
    Value(Box<u32>),
}

struct UnrelatedMarker;

#[redbdber]
struct UnrelatedMarkerField {
    id: u8,
    marker: PhantomData<UnrelatedMarker>,
}
