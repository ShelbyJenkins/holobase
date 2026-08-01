use super::*;
use crate::__private::{RkyvAdmitted, assert_archived_size_sum, assert_storable, cmp_field_at};

pub use crate::logical::table::*;

mod table_example {
    use super::*;

    #[derive(Clone, Copy)]
    pub struct Humans<const VERSION: u64>;

    impl<const VERSION: u64> Sealed for Humans<VERSION> {}

    impl<const VERSION: u64> RecordTable for Humans<VERSION> {
        type Key = u64;
        type Record = Human;

        const ID: RecordIdentifier<'static> = RecordIdentifier::try_new("Humans", VERSION);
    }

    #[derive(Clone, Copy)]
    pub struct HumansIndexed<const VERSION: u64>;

    impl<const VERSION: u64> Sealed for HumansIndexed<VERSION> {}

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
}

// #[redbdber]
// struct Human {
//     #[redbdber(many)]
//     created: u64,

//     #[redbdber(many)]
//     updated: u64,

//     #[redbdber(unique)]
//     email: String,

//     status: HumanStatus,

//     #[redbdber(payload)]
//     photo: Vec<u8>,
// }
// and record_table!(u64, Human, Humans, 1)
// and record_table!(u64, Human, HumansIndexed, 1, indexes(email, created))
//
// Declaration order is comparison order, so the attribute no longer carries a
// rank and the struct is written in the order it compares.

#[derive(::rkyv::Archive, ::rkyv::Serialize, ::rkyv::Deserialize)]
#[rkyv(crate = ::rkyv)]
pub struct Human {
    created: u64,
    updated: u64,
    email: String,
    status: HumanStatus,
    photo: Vec<u8>,
}

// The attribute reserves the declaration traits for itself. This impl is what
// makes the ones below legal, and it is the whole of what the seal asks for.

impl Sealed for Human {}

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

impl FieldSchema<TS!(status)> for Human {
    type Value = HumanStatus;

    #[inline(always)]
    fn project(&self) -> &Self::Value {
        &self.status
    }

    #[inline(always)]
    fn project_archived(record: &::rkyv::Archived<Self>) -> &::rkyv::Archived<Self::Value> {
        &record.status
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
// `#[redbdber]` emits `Ordered::cmp_view` from this same order as a
// straight-line comparator; this slice records the order for the persistent id.

impl FieldsSchema for Human {
    const FIELDS: &'static [FieldDesc<Self>] = &[
        FieldDesc::compared::<TS!(created)>(),
        FieldDesc::compared::<TS!(updated)>(),
        FieldDesc::compared::<TS!(email)>(),
        FieldDesc::compared::<TS!(status)>(),
        FieldDesc::payload::<TS!(photo)>(),
    ];
}

// This eager witness validates the complete descriptor catalog at `cargo
// check`. Each comparator step separately checks its position and role.
const _: () = FieldDesc::<Human>::assert_catalog::<5, 4>();

// The hidden placement proof is emitted from the field types. Every represented
// child enters the archived graph through its `Storable` contract.
unsafe impl RkyvAdmitted for Human {
    const STRUCTURE_CHECK: () = {
        assert_archived_size_sum::<Self>(
            ::core::mem::size_of::<::rkyv::Archived<u64>>()
                + ::core::mem::size_of::<::rkyv::Archived<u64>>()
                + ::core::mem::size_of::<::rkyv::Archived<String>>()
                + ::core::mem::size_of::<::rkyv::Archived<HumanStatus>>()
                + ::core::mem::size_of::<::rkyv::Archived<Vec<u8>>>(),
        );
        assert_storable::<u64>();
        assert_storable::<String>();
        assert_storable::<HumanStatus>();
        assert_storable::<Vec<u8>>();
    };
}

// `#[redbdber]` emits this impl only for a record with at least one compared
// field, and the witness restates that from the descriptor list, so the impl
// cannot outlive the fields that justify it. Making every field a payload
// removes these two lines and with them every ordered position the record could
// occupy.
impl Orderable for Human {
    const ORDER_CHECK: () = FieldDesc::<Self>::assert_any_compared();

    // Validation walks the whole archived record, so leaving it on this path
    // would re-check `email`'s UTF-8 and `photo`'s bounds at every level of
    // every lookup, for a comparator that stops at `created` most of the time
    // and never reads `photo` at all. `Storable::view` still validates.
    unsafe fn view_for_cmp(bytes: &[u8]) -> Self::View<'_> {
        // SAFETY: `access_unchecked` forms a reference to the archived root
        // without checking that the bytes describe one, so it needs both
        // halves of this method's contract. The caller owes bytes that
        // `Storable::bytes` produced, which the `redb::Key` impl gets from
        // redb having stored them. Alignment is owed by `RkyvAdmitted`, whose
        // `STRUCTURE_CHECK` above admits every type this record reaches, so
        // nothing in the graph needs more than byte alignment.
        unsafe { ::rkyv::access_unchecked::<::rkyv::Archived<Human>>(bytes) }
    }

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
        match cmp_field_at::<Self, TS!(status), 3>(left, right) {
            core::cmp::Ordering::Equal => {}
            ordering => return ordering,
        }
        core::cmp::Ordering::Equal
    }
}

const _: () = assert_storable::<Human>();
const _: () = assert_ordered::<Human>();

impl Storable for Human {
    const SCHEMA_ID: &'static str = fields_schema_id!(Human);
    type Input = Human;
    type Owned = Human;
    type View<'a> = &'a ::rkyv::Archived<Human>;
    type Bytes<'a> = ::rkyv::util::AlignedVec;

    fn as_input(&self) -> &Self::Input {
        self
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

// Conceptual expansion of:
// #[redbdber]
// enum HumanStatus {
//     Active,
//     Suspended(String),
// }
//

// `#[redbdber]` prepends these three lines to the item before emitting the
// contracts below (see `expand_storable` in the derive crate).
#[derive(::rkyv::Archive, ::rkyv::Serialize, ::rkyv::Deserialize)]
#[rkyv(crate = ::rkyv)]
pub enum HumanStatus {
    Active,
    Suspended(String),
}

impl Sealed for HumanStatus {}

impl VariantSchema<TS!(Active)> for HumanStatus {
    type Payload = ();
}

impl VariantSchema<TS!(Suspended)> for HumanStatus {
    type Payload = (String,);
}

impl VariantsSchema for HumanStatus {
    const VARIANTS: &'static [VariantDesc<Self>] = &[
        VariantDesc::of::<TS!(Active)>(),
        VariantDesc::of::<TS!(Suspended)>(),
    ];
}

unsafe impl RkyvAdmitted for HumanStatus {
    const STRUCTURE_CHECK: () = {
        assert_storable::<String>();
    };
}

// Variant order already separates `Active` from `Suspended`, so an enum is
// ordered as soon as every payload its comparator descends into is.
impl Orderable for HumanStatus {
    const ORDER_CHECK: () = {
        assert_ordered::<String>();
    };

    unsafe fn view_for_cmp(bytes: &[u8]) -> Self::View<'_> {
        // SAFETY: as for `Human`. The caller owes bytes from `Storable::bytes`,
        // and this enum's `STRUCTURE_CHECK` admits its one payload type, so the
        // archived graph is readable at byte alignment.
        unsafe { ::rkyv::access_unchecked::<ArchivedHumanStatus>(bytes) }
    }

    fn cmp_view(left: &Self::View<'_>, right: &Self::View<'_>) -> core::cmp::Ordering {
        Self::cmp_archived(*left, *right)
    }

    fn cmp_archived(
        left: &::rkyv::Archived<Self>,
        right: &::rkyv::Archived<Self>,
    ) -> core::cmp::Ordering {
        match (left, right) {
            (ArchivedHumanStatus::Active, ArchivedHumanStatus::Active) => {
                core::cmp::Ordering::Equal
            }
            (ArchivedHumanStatus::Active, ArchivedHumanStatus::Suspended(_)) => {
                core::cmp::Ordering::Less
            }
            (ArchivedHumanStatus::Suspended(_), ArchivedHumanStatus::Active) => {
                core::cmp::Ordering::Greater
            }
            (ArchivedHumanStatus::Suspended(left), ArchivedHumanStatus::Suspended(right)) => {
                String::cmp_archived(left, right)
            }
        }
    }
}

const _: () = assert_storable::<HumanStatus>();

const _: () = assert_ordered::<HumanStatus>();

impl Storable for HumanStatus {
    const SCHEMA_ID: &'static str = variants_schema_id!(HumanStatus);
    type Input = HumanStatus;
    type Owned = HumanStatus;
    type View<'a> = &'a ArchivedHumanStatus;
    type Bytes<'a> = ::rkyv::util::AlignedVec;

    fn as_input(&self) -> &Self::Input {
        self
    }

    fn bytes(value: &Self::Input) -> Result<Self::Bytes<'_>, CodecErr> {
        const { assert_storable::<HumanStatus>() };

        ::rkyv::to_bytes::<::rkyv::rancor::Error>(value)
            .map_err(|error| CodecErr::new(CodecPhase::Bytes, error.to_string()))
    }

    fn view(bytes: &[u8]) -> Result<Self::View<'_>, CodecErr> {
        const { assert_storable::<HumanStatus>() };

        ::rkyv::access::<ArchivedHumanStatus, ::rkyv::rancor::Error>(bytes)
            .map_err(|error| CodecErr::new(CodecPhase::View, error.to_string()))
    }

    fn to_owned(view: Self::View<'_>) -> Result<Self::Owned, CodecErr> {
        ::rkyv::deserialize::<HumanStatus, ::rkyv::rancor::Error>(view)
            .map_err(|error| CodecErr::new(CodecPhase::ToOwned, error.to_string()))
    }
}

#[cfg(test)]
mod schema_id_is_rendered_at_compile_time {
    use super::*;

    #[test]
    fn record_and_enum_ids_render_through_their_nested_shapes() {
        // `const` bindings, so a failure here would already be a build error;
        // the assertions pin the bytes redb will see.
        const HUMAN: &str = <Human as Storable>::SCHEMA_ID;
        const STATUS: &str = <HumanStatus as Storable>::SCHEMA_ID;

        assert_eq!(STATUS, "[Active:unit|Suspended:(string,)]");
        assert_eq!(
            HUMAN,
            "<(created:u64),(updated:u64),(email:string),\
             (status:[Active:unit|Suspended:(string,)]),(photo|(u8))>"
        );
    }

    #[test]
    fn generic_wrappers_nest_a_record_id() {
        assert_eq!(<Vec<u8> as Storable>::SCHEMA_ID, "(u8)");
        assert_eq!(<Option<u64> as Storable>::SCHEMA_ID, "?(u64)");
        assert_eq!(<Box<[u8; 4]> as Storable>::SCHEMA_ID, "box((u8;4))");
        assert_eq!(
            <Result<u64, String> as Storable>::SCHEMA_ID,
            "[Ok:(u64,)|Err:(string,)]"
        );
    }
}
