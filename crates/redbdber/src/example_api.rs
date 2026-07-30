use super::*;
use crate::__private::{assert_archived_size_sum, assert_storable, cmp_field_at, RkyvAdmitted};

pub use crate::logical_new::table::*;

// Conceptual expansion of:
// #[redbdber]
// struct Human {
//     #[redbdber(many)]
//     created: u64,

//     #[redbdber(many)]
//     updated: u64,

//     #[redbdber(unique)]
//     email: String,

//     #[redbdber(payload)]
//     photo: Vec<u8>,
// }
// and record_table!(u64, Human, Humans, 1)
// and record_table!(u64, Human, HumansIndexed, 1, indexes(email, created))
//
// Declaration order is comparison order, so the attribute no longer carries a
// rank and the struct is written in the order it compares.

// `#[redbdber]` prepends these three lines to the item before emitting the
// contracts below (see `expand_storable` in the derive crate).
#[derive(::rkyv::Archive, ::rkyv::Serialize, ::rkyv::Deserialize)]
#[rkyv(crate = ::rkyv)]
pub struct Human {
    created: u64,
    updated: u64,
    email: String,
    photo: Vec<u8>,
}

// One declaration per field, keyed by name. No position to keep in step with
// anything, and no link to the next field.

impl FieldSchema<TS!(created)> for Human {
    type Value = u64;

    #[inline(always)]
    fn project(&self) -> &Self::Value {
        &self.created
    }

    #[inline(always)]
    fn project_archived(record: &::rkyv::Archived<Self>) -> &::rkyv::Archived<Self::Value> {
        &record.created
    }
}

impl FieldSchema<TS!(updated)> for Human {
    type Value = u64;

    #[inline(always)]
    fn project(&self) -> &Self::Value {
        &self.updated
    }

    #[inline(always)]
    fn project_archived(record: &::rkyv::Archived<Self>) -> &::rkyv::Archived<Self::Value> {
        &record.updated
    }
}

impl FieldSchema<TS!(email)> for Human {
    type Value = String;

    #[inline(always)]
    fn project(&self) -> &Self::Value {
        &self.email
    }

    #[inline(always)]
    fn project_archived(record: &::rkyv::Archived<Self>) -> &::rkyv::Archived<Self::Value> {
        &record.email
    }
}

impl FieldSchema<TS!(photo)> for Human {
    type Value = Vec<u8>;

    #[inline(always)]
    fn project(&self) -> &Self::Value {
        &self.photo
    }

    #[inline(always)]
    fn project_archived(record: &::rkyv::Archived<Self>) -> &::rkyv::Archived<Self::Value> {
        &record.photo
    }
}

// The order, in one place. Reordering comparison is reordering these lines.
// `#[redbdber]` emits `Storable::cmp_view` from this same order as a
// straight-line comparator; this slice records the order for the persistent id.

impl FieldsSchema for Human {
    const FIELDS: &'static [FieldDesc<Self>] = &[
        FieldDesc::compared::<TS!(created)>(),
        FieldDesc::compared::<TS!(updated)>(),
        FieldDesc::compared::<TS!(email)>(),
        FieldDesc::payload::<TS!(photo)>(),
    ];
}

// This eager witness validates the complete descriptor catalog at `cargo
// check`. Each comparator step separately checks its position and role.
const _: () = assert_fields::<Human, 4, 3>();

// The hidden placement proof is emitted from the field types. Every represented
// child enters the archived graph through its `Storable` contract.
unsafe impl RkyvAdmitted for Human {
    const STRUCTURE_CHECK: () = {
        assert_archived_size_sum::<Self>(
            ::core::mem::size_of::<::rkyv::Archived<u64>>()
                + ::core::mem::size_of::<::rkyv::Archived<u64>>()
                + ::core::mem::size_of::<::rkyv::Archived<String>>()
                + ::core::mem::size_of::<::rkyv::Archived<Vec<u8>>>(),
        );
        assert_storable::<u64>();
        assert_storable::<String>();
        assert_storable::<Vec<u8>>();
    };
}

const _: () = assert_storable::<Human>();

impl Storable for Human {
    type Schema = Fields<Human>;
    type Input = Human;
    type Owned = Human;
    type View<'a> = &'a ::rkyv::Archived<Human>;
    type Bytes<'a> = ::rkyv::util::AlignedVec;

    fn cmp_view(left: &Self::View<'_>, right: &Self::View<'_>) -> core::cmp::Ordering {
        Self::cmp_archived(*left, *right)
    }

    // The comparator is emitted straight-line in declared order. Each
    // operation is bound to its descriptor position, role, value type, and
    // archived projection. `photo` is a payload, so it is absent.
    fn cmp_archived(
        left: &::rkyv::Archived<Self>,
        right: &::rkyv::Archived<Self>,
    ) -> core::cmp::Ordering {
        match cmp_field_at::<Self, TS!(created), 0>(left, right) {
            core::cmp::Ordering::Equal => {}
            ordering => return ordering,
        }
        match cmp_field_at::<Self, TS!(updated), 1>(left, right) {
            core::cmp::Ordering::Equal => {}
            ordering => return ordering,
        }
        match cmp_field_at::<Self, TS!(email), 2>(left, right) {
            core::cmp::Ordering::Equal => {}
            ordering => return ordering,
        }
        core::cmp::Ordering::Equal
    }

    fn bytes(value: &Self::Input) -> Result<Self::Bytes<'_>, CodecErr> {
        const { assert_storable::<Human>() };

        ::rkyv::to_bytes::<::rkyv::rancor::Error>(value)
            .map_err(|error| CodecErr::new(CodecPhase::Bytes, error.to_string()))
    }

    fn view(bytes: &[u8]) -> Result<Self::View<'_>, CodecErr> {
        const { assert_storable::<Human>() };

        ::rkyv::access::<::rkyv::Archived<Human>, ::rkyv::rancor::Error>(bytes)
            .map_err(|error| CodecErr::new(CodecPhase::View, error.to_string()))
    }

    fn to_owned(view: Self::View<'_>) -> Result<Self::Owned, CodecErr> {
        ::rkyv::deserialize::<Human, ::rkyv::rancor::Error>(view)
            .map_err(|error| CodecErr::new(CodecPhase::ToOwned, error.to_string()))
    }
}

#[derive(Clone, Copy)]
pub struct Humans<const VERSION: u64>;

impl<const VERSION: u64> RecordTable for Humans<VERSION> {
    type Key = u64;
    type Record = Human;

    const ID: RecordIdentifier<'static> = RecordIdentifier::try_new("Humans", VERSION);
}

#[derive(Clone, Copy)]
pub struct HumansIndexed<const VERSION: u64>;

impl<const VERSION: u64> RecordTable for HumansIndexed<VERSION> {
    type Key = u64;
    type Record = Human;

    const ID: RecordIdentifier<'static> = RecordIdentifier::try_new("HumansIndexed", VERSION);

    fn physical_name() -> String {
        todo!()
    }
}

impl<const VERSION: u64> IndexedRecordTable for HumansIndexed<VERSION> {
    const INDEXES: &'static [IndexSpec<Human>] = &[
        IndexSpec::multi::<TS!(created)>(),
        IndexSpec::unique::<TS!(email)>(),
    ];
}

impl<const VERSION: u64> HumansIndexed<VERSION> {
    pub fn created(self) -> MultimapIndex<Self, TS!(created)> {
        MultimapIndex::new()
    }

    pub fn email(self) -> Index<Self, TS!(email)> {
        Index::new()
    }
}

fn example_query_human_by_email(read: &::redb::ReadTransaction, email: &str) {
    let by_email = HumansIndexed::<1>.email().open(read).unwrap();
    let _ = by_email.get(email).unwrap();
}

fn example_query_humans_by_created(read: &::redb::ReadTransaction, created: &u64) {
    let by_created = HumansIndexed::<1>.created().open(read).unwrap();
    let _ = by_created.get(created).unwrap();
}
