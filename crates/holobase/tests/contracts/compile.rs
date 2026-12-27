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
use holobase::{database, holobase, record_table};

#[holobase]
struct Parent {
    id: u64,
}

record_table!(
    /// A comment on a table.
    u64, Parent, R, 1,
    indexes(
        /// A comment on an index.
        unique id,
    ),
);
record_table!(u64, Parent, E, 1);

type BoxedUnit = Box<()>;

#[holobase(newtype)]
struct WrappedList(Vec<BoxedUnit>);

#[holobase]
struct ArchivedList {
    values: Vec<BoxedUnit>,
    wrapped: WrappedList,
    flag: [(); 2],
}

record_table!(ArchivedList, ArchivedList, Lists, 0xff, indexes(unique flag));
type ListAlias<const N: u128> = Lists<255>;
database! { ListsDb<1u64> { lists: ListAlias<18446744073709551617> } }

database! {
    /// A comment on a database, whose tables have the names of type parameters.
    CommentedDatabase<1> {
        /// A comment on its table.
        r: R<1>,
        e: E<1>,
    }
}

mod domain {
    use holobase::holobase;

    #[holobase]
    pub struct Imported {
        id: u64,
    }

    pub type Alias = Imported;
}

mod nested {
    use super::domain::Alias as ImportedAlias;
    use holobase::holobase;

    #[holobase]
    struct Local {
        id: u64,
    }

    #[holobase]
    struct ConcretePaths {
        local: self::Local,
        parent: super::Parent,
        imported: ImportedAlias,
    }
}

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
    borrowed_marker: PhantomData<&'static str>,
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

#[holobase]
enum Archived {
    Value(u64),
}

/// rkyv's code for an enum has these names too.
#[holobase]
enum Tag {
    Value(u64),
}

#[holobase]
enum VariantA {
    A(self::Tag),
    AEnum(u64),
}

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
