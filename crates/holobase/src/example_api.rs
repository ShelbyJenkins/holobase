use super::*;
use crate::__private::{
    KeyPart, RkyvAdmitted, assert_archived_size_sum, assert_storable, cmp_field_at,
    cmp_key_field_at,
};

pub use crate::logical::table::*;

mod database_example {
    use super::{table_example::Humans, *};

    fn example_database(path: &std::path::Path, human: &Human) {
        let tables = [Humans::<1>::SPEC];
        let missing = Database::open_existing(path, &tables);
        assert!(matches!(missing, Err(DatabaseErr::FileMissing)));
        let database = Database::create_new(path, &tables).unwrap();
        let second = Database::create_new(path, &tables);
        assert!(matches!(second, Err(DatabaseErr::FileExists)));
        let second = Database::open_or_create(path, &tables);
        assert!(matches!(second, Err(DatabaseErr::AlreadyOpen)));

        // The table is there before anything is written to it.
        let read = database.read().unwrap();
        assert_eq!(Humans::<1>.open(&read).unwrap().len().unwrap(), 0);

        let write = database.write().unwrap();
        let mut humans = Humans::<1>.open_write(&write).unwrap();
        humans.insert(&1, human).unwrap();
        drop(humans);
        write.commit().unwrap();

        // Dropped without a commit, so the record stays.
        let write = database.write().unwrap();
        Humans::<1>.open_write(&write).unwrap().remove(&1).unwrap();
        drop(write);

        let read = database.read().unwrap();
        assert_eq!(Humans::<1>.open(&read).unwrap().len().unwrap(), 1);
        drop(database);

        // Indexes that have changed in the code change in the file only on request.
        let database = match Database::open_existing(path, &tables) {
            Err(DatabaseErr::IndexesChanged { .. }) => Database::reconcile(path, &tables),
            opened => opened,
        };
        assert!(database.is_ok());
    }
}

mod table_example {
    use super::*;

    #[derive(Clone, Copy)]
    pub struct Humans<const VERSION: u64>;

    impl<const VERSION: u64> Sealed for Humans<VERSION> {}

    impl<const VERSION: u64> RecordTable for Humans<VERSION> {
        type Key = u64;
        type Record = Human;
        type Reader = RecordReader<Self>;
        type Writer<'write> = RecordWriter<'write, Self>;

        const ID: RecordIdentifier<'static> = RecordIdentifier::try_new("Humans", VERSION);
        const KEY_SCHEMA_ID: &'static str = schema_id!(u64);
        const RECORD_SCHEMA_ID: &'static str = schema_id!(Human);
    }

    impl<const VERSION: u64> UnindexedRecordTable for Humans<VERSION> {}

    fn example_write_human(write: &WriteTransaction, id: &u64, human: &Human) {
        let mut humans = Humans::<1>.open_write(write).unwrap();
        humans.insert(id, human).unwrap();
        assert!(matches!(humans.insert(id, human), Err(TableErr::KeyExists)));
        assert!(humans.replace(id, human).unwrap());
        // Copied out, because nothing can be written while a record is borrowed.
        let stored = humans.get(id).unwrap().unwrap().to_owned().unwrap();
        assert!(humans.replace(id, &stored).unwrap());
        assert!(humans.remove(id).unwrap());
        assert!(!humans.replace(id, human).unwrap());
        assert!(!humans.remove(id).unwrap());
    }

    fn example_read_humans(read: &ReadTransaction) {
        let humans = Humans::<1>.open(read).unwrap();
        for row in humans.range(10..20).unwrap() {
            let (id, _human) = row.unwrap();
            assert!((10..20).contains(&id.view().unwrap()));
        }
        // All records, the last one first.
        let all = humans.range(..).unwrap().rev().map(Result::unwrap);
        assert_eq!(all.count() as u64, humans.len().unwrap());
    }
}

mod indexed_table_example {
    use super::*;
    use std::ops::Deref;

    #[derive(Clone, Copy)]
    pub struct HumansIndexed<const VERSION: u64>;

    impl<const VERSION: u64> Sealed for HumansIndexed<VERSION> {}

    impl<const VERSION: u64> RecordTable for HumansIndexed<VERSION> {
        type Key = u64;
        type Record = Human;
        type Reader = HumansIndexedReader<VERSION>;
        type Writer<'write> = IndexedRecordWriter<'write, Self>;

        const ID: RecordIdentifier<'static> = RecordIdentifier::try_new("HumansIndexed", VERSION);
        const KEY_SCHEMA_ID: &'static str = schema_id!(u64);
        const RECORD_SCHEMA_ID: &'static str = schema_id!(Human);

        const PHYSICAL_NAME: &'static str = Self::INDEXED_PHYSICAL_NAME;
    }

    impl<const VERSION: u64> IndexedRecordTable for HumansIndexed<VERSION> {
        const INDEXES: &'static [IndexSpec<Self>] = &[
            IndexSpec::multi::<TS!(created)>(),
            IndexSpec::unique::<TS!(email)>(),
        ];

        type ReaderInWrite<'write> = HumansIndexedReader<VERSION, &'write WriteTransaction>;
    }

    impl<const VERSION: u64> IndexSchemaIdentity<TS!(created)> for HumansIndexed<VERSION> {
        const SCHEMA_ID: &'static str = schema_id!(u64);
    }

    impl<const VERSION: u64> IndexSchemaIdentity<TS!(email)> for HumansIndexed<VERSION> {
        const SCHEMA_ID: &'static str = schema_id!(String);
    }

    /// `HumansIndexed` in a transaction, with a function for each index.
    pub struct HumansIndexedReader<const VERSION: u64, Tx: Transaction = ReadTransaction> {
        records: RecordReader<HumansIndexed<VERSION>, Tx>,
        created: MultimapIndex<HumansIndexed<VERSION>, TS!(created), Tx>,
        email: Index<HumansIndexed<VERSION>, TS!(email), Tx>,
    }

    impl<const VERSION: u64, Tx: Transaction> HumansIndexedReader<VERSION, Tx> {
        pub fn new(transaction: &Tx) -> Self {
            Self {
                records: RecordReader::new(transaction),
                created: MultimapIndex::new(),
                email: Index::new(),
            }
        }

        pub fn created(&self) -> MultimapIndexReader<'_, HumansIndexed<VERSION>, TS!(created), Tx> {
            MultimapIndexReader::new(&self.created, &self.records)
        }

        pub fn email(&self) -> IndexReader<'_, HumansIndexed<VERSION>, TS!(email), Tx> {
            IndexReader::new(&self.email, &self.records)
        }
    }

    impl<const VERSION: u64, Tx: Transaction> Deref for HumansIndexedReader<VERSION, Tx> {
        type Target = RecordReader<HumansIndexed<VERSION>, Tx>;

        fn deref(&self) -> &Self::Target {
            &self.records
        }
    }

    impl<'write, const VERSION: u64> ReaderInWrite<'write, HumansIndexed<VERSION>>
        for HumansIndexedReader<VERSION, &'write WriteTransaction>
    {
        fn new(write: &'write WriteTransaction) -> Self {
            Self::new(&write)
        }

        fn tables(
            &mut self,
        ) -> (
            &mut RecordReader<HumansIndexed<VERSION>, &'write WriteTransaction>,
            impl AsMut<[&mut dyn IndexWriter<'write, HumansIndexed<VERSION>>]>,
        ) {
            (
                &mut self.records,
                [
                    &mut self.created as &mut dyn IndexWriter<'write, _>,
                    &mut self.email,
                ],
            )
        }
    }

    fn example_write_human(write: &WriteTransaction, human: &Human) {
        let mut humans = HumansIndexed::<1>.open_write(write).unwrap();
        humans.insert(&1, human).unwrap();
        // `email` is unique, so a second record cannot have the same one.
        assert!(matches!(
            humans.insert(&2, human),
            Err(TableErr::ValueExists { .. })
        ));
        assert!(humans.replace(&1, human).unwrap());
        assert!(humans.remove(&1).unwrap());
        humans.insert(&2, human).unwrap();
    }

    fn example_query_human_by_email(read: &ReadTransaction, email: &str) {
        let humans = HumansIndexedReader::<1>::new(read);
        if let Some((_id, human)) = humans.email().get(email).unwrap() {
            assert_eq!(human.view().unwrap().email, *email);
        }
    }

    fn example_query_humans_by_created(read: &ReadTransaction, created: &u64) {
        let humans = HumansIndexedReader::<1>::new(read);
        for row in humans.created().get(created).unwrap() {
            let (_id, human) = row.unwrap();
            assert_eq!(human.view().unwrap().created, *created);
        }
        // Everyone created since then, the newest first.
        for row in humans.created().range(created..).unwrap().rev() {
            let (_id, human) = row.unwrap();
            assert!(human.view().unwrap().created >= *created);
        }
    }
}

mod tables_as_fields_example {
    use super::{
        indexed_table_example::{HumansIndexed, HumansIndexedReader},
        table_example::Humans,
        *,
    };

    pub struct AppDatabase(Database);

    impl AppDatabase {
        const TABLES: &'static [TableSpec] = &[Humans::<1>::SPEC, HumansIndexed::<1>::SPEC];

        pub fn open_or_create(path: impl AsRef<std::path::Path>) -> Result<Self, DatabaseErr> {
            Database::open_or_create(path, Self::TABLES).map(Self)
        }

        pub fn read(&self) -> Result<AppRead, DatabaseErr> {
            let transaction = self.0.read()?;

            Ok(AppRead {
                humans: RecordReader::new(&transaction),
                humans_indexed: HumansIndexedReader::new(&transaction),
            })
        }

        /// Commits the changes if `change` succeeds and drops them if it fails.
        ///
        /// Only one write runs at a time, so a second one started inside
        /// `change` would wait forever.
        pub fn write<R, E: From<TableErr>>(
            &self,
            change: impl FnOnce(&mut AppWrite<'_>) -> Result<R, E>,
        ) -> Result<R, E> {
            let transaction = self.0.write().map_err(TableErr::from)?;
            let result = change(&mut AppWrite {
                humans: RecordWriter::new(&transaction),
                humans_indexed: IndexedRecordWriter::new(&transaction),
            })?;
            transaction.commit().map_err(TableErr::from)?;

            Ok(result)
        }
    }

    pub struct AppRead {
        pub humans: RecordReader<Humans<1>>,
        pub humans_indexed: HumansIndexedReader<1>,
    }

    pub struct AppWrite<'write> {
        pub humans: RecordWriter<'write, Humans<1>>,
        pub humans_indexed: IndexedRecordWriter<'write, HumansIndexed<1>>,
    }

    fn example_write_and_read(database: &AppDatabase, human: &Human) {
        database
            .write(|tx| {
                tx.humans.insert(&1, human)?;
                tx.humans_indexed.insert(&1, human)
            })
            .unwrap();

        // The insert fails because the email is taken, so nothing is removed.
        let failed = database.write(|tx| {
            tx.humans.remove(&1)?;
            tx.humans_indexed.insert(&2, human)
        });
        assert!(matches!(failed, Err(TableErr::ValueExists { .. })));

        let read = database.read().unwrap();
        assert!(read.humans.get(&1).unwrap().is_some());
    }

    fn example_query_by_index(database: &AppDatabase, human: &Human) -> Result<(), QueryErr> {
        let read = database.read()?;
        if let Some((_id, found)) = read.humans_indexed.email().get(&human.email)? {
            assert_eq!(found.view()?.email, human.email);
        }
        for row in read.humans_indexed.created().get(&human.created)? {
            let (_id, found) = row?;
            assert_eq!(found.view()?.created, human.created);
        }

        Ok(())
    }

    /// The same lookups inside a write. They see what it has changed so far.
    fn example_query_in_a_write(database: &AppDatabase, email: &str) -> Result<(), QueryErr> {
        database.write(|tx| {
            if let Some((id, human)) = tx.humans_indexed.email().get_owned(email)? {
                assert!(tx.humans_indexed.remove(&id)?);
                assert!(tx.humans_indexed.email().get(email)?.is_none());
                tx.humans_indexed.insert(&id, &human)?;
            }

            Ok(())
        })
    }
}

// #[holobase]
// struct Human {
//     #[holobase(many)]
//     created: u64,

//     #[holobase(many)]
//     updated: u64,

//     #[holobase(unique)]
//     email: String,

//     status: HumanStatus,

//     #[holobase(payload)]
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
    const ARCHIVED_OFFSET: usize = ::core::mem::offset_of!(::rkyv::Archived<Self>, created);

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
    const ARCHIVED_OFFSET: usize = ::core::mem::offset_of!(::rkyv::Archived<Self>, updated);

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
    const ARCHIVED_OFFSET: usize = ::core::mem::offset_of!(::rkyv::Archived<Self>, email);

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
    const ARCHIVED_OFFSET: usize = ::core::mem::offset_of!(::rkyv::Archived<Self>, status);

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
    const ARCHIVED_OFFSET: usize = ::core::mem::offset_of!(::rkyv::Archived<Self>, photo);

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
// `#[holobase]` emits `Ordered::cmp_view` from this same order as a
// straight-line comparator; this slice records the order for the persistent id.

impl FieldsSchema for Human {
    const FIELDS: &'static [FieldDesc] = &[
        FieldDesc::compared::<Self, TS!(created)>(),
        FieldDesc::compared::<Self, TS!(updated)>(),
        FieldDesc::compared::<Self, TS!(email)>(),
        FieldDesc::compared::<Self, TS!(status)>(),
        FieldDesc::payload::<Self, TS!(photo)>(),
    ];
}

// This eager witness validates the complete descriptor catalog at `cargo
// check`. Each comparator step separately checks its position and role.
const _: () = FieldDesc::assert_catalog::<Human, 5, 4>();

// The hidden placement proof is emitted from the field types. Every represented
// child enters the archived graph through its `Storable` contract.
impl RkyvAdmitted for Human {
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

// `#[holobase]` emits this impl only for a record with at least one compared
// field, and the witness restates that from the descriptor list, so the impl
// cannot outlive the fields that justify it. Making every field a payload
// removes these two lines and with them every ordered position the record could
// occupy.
impl Orderable for Human {
    const ORDER_CHECK: () = FieldDesc::assert_any_compared::<Self>();

    // Validation walks the whole archived record, so leaving it on this path
    // would re-check `email`'s UTF-8 and `photo`'s bounds at every level of
    // every lookup, for a comparator that stops at `created` most of the time
    // and never reads `photo` at all. `Storable::view` still validates.
    fn cmp_key(left: &[u8], right: &[u8]) -> core::cmp::Ordering {
        Self::cmp_key_part(&KeyPart::root(left), &KeyPart::root(right))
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

    // The same steps inside unchecked keys. Each field is checked when it is
    // reached, so a comparison that `created` decides checks nothing else.
    #[inline(always)]
    fn cmp_key_part(
        left: &KeyPart<'_, ::rkyv::Archived<Self>>,
        right: &KeyPart<'_, ::rkyv::Archived<Self>>,
    ) -> core::cmp::Ordering {
        cmp_key_field_at::<Self, TS!(created), 0>(left, right)
            .then_with(|| cmp_key_field_at::<Self, TS!(updated), 1>(left, right))
            .then_with(|| cmp_key_field_at::<Self, TS!(email), 2>(left, right))
            .then_with(|| cmp_key_field_at::<Self, TS!(status), 3>(left, right))
    }
}

const _: () = assert_storable::<Human>();
const _: () = assert_ordered::<Human>();

impl Storable for Human {
    const SCHEMA: &'static Schema = &Schema::fields(Self::FIELDS);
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
// #[holobase]
// enum HumanStatus {
//     Active,
//     Suspended(String),
// }
//

// `#[holobase]` prepends these three lines to the item before emitting the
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
    const VARIANTS: &'static [VariantDesc] = &[
        VariantDesc::of::<Self, TS!(Active)>(),
        VariantDesc::of::<Self, TS!(Suspended)>(),
    ];
}

impl RkyvAdmitted for HumanStatus {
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

    fn cmp_key(left: &[u8], right: &[u8]) -> core::cmp::Ordering {
        Self::cmp_key_part(&KeyPart::root(left), &KeyPart::root(right))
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

    // An archived enum is `repr(u8)`: the variant's number, then its payload,
    // with no gap because every archived type has alignment one.
    #[inline(always)]
    fn cmp_key_part(
        left: &KeyPart<'_, ::rkyv::Archived<Self>>,
        right: &KeyPart<'_, ::rkyv::Archived<Self>>,
    ) -> core::cmp::Ordering {
        const {
            assert_archived_size_sum::<Self>(
                1 + ::core::mem::size_of::<::rkyv::Archived<String>>(),
            );
        }
        match (left.part::<u8>(0).bytes(), right.part::<u8>(0).bytes()) {
            ([0], [0]) => core::cmp::Ordering::Equal,
            ([0], [1]) => core::cmp::Ordering::Less,
            ([1], [0]) => core::cmp::Ordering::Greater,
            ([1], [1]) => String::cmp_key_part(&left.part(1), &right.part(1)),
            _ => CodecErr::raise("no such variant"),
        }
    }
}

const _: () = assert_storable::<HumanStatus>();

const _: () = assert_ordered::<HumanStatus>();

impl Storable for HumanStatus {
    const SCHEMA: &'static Schema = &Schema::variants(Self::VARIANTS);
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

// Conceptual expansion of:
// #[holobase(newtype)]
// struct HumanId(u64);
//
// In the file it is the `u64` inside: same bytes, same order, same schema id.

#[derive(::rkyv::Archive, ::rkyv::Serialize, ::rkyv::Deserialize)]
#[rkyv(crate = ::rkyv)]
pub struct HumanId(u64);

impl Sealed for HumanId {}

impl RkyvAdmitted for HumanId {
    const STRUCTURE_CHECK: () = {
        assert_archived_size_sum::<Self>(::core::mem::size_of::<::rkyv::Archived<u64>>());
        assert_storable::<u64>();
    };
}

impl Orderable for HumanId {
    const ORDER_CHECK: () = assert_ordered::<u64>();

    fn cmp_key(left: &[u8], right: &[u8]) -> core::cmp::Ordering {
        u64::cmp_key(left, right)
    }

    fn cmp_view(left: &Self::View<'_>, right: &Self::View<'_>) -> core::cmp::Ordering {
        u64::cmp_view(left, right)
    }

    fn cmp_archived(
        left: &::rkyv::Archived<Self>,
        right: &::rkyv::Archived<Self>,
    ) -> core::cmp::Ordering {
        u64::cmp_archived(&left.0, &right.0)
    }

    // The only field, so it starts where the newtype starts.
    #[inline(always)]
    fn cmp_key_part(
        left: &KeyPart<'_, ::rkyv::Archived<Self>>,
        right: &KeyPart<'_, ::rkyv::Archived<Self>>,
    ) -> core::cmp::Ordering {
        u64::cmp_key_part(&left.part(0), &right.part(0))
    }
}

const _: () = assert_storable::<HumanId>();
const _: () = assert_ordered::<HumanId>();

impl Storable for HumanId {
    const SCHEMA: &'static Schema = u64::SCHEMA;
    type Input = HumanId;
    type Owned = HumanId;
    type View<'a> = <u64 as Storable>::View<'a>;
    type Bytes<'a> = <u64 as Storable>::Bytes<'a>;

    fn as_input(&self) -> &Self::Input {
        self
    }

    fn fixed_width() -> Option<usize> {
        u64::fixed_width()
    }

    fn bytes(value: &Self::Input) -> Result<Self::Bytes<'_>, CodecErr> {
        u64::bytes(value.0.as_input())
    }

    fn view(bytes: &[u8]) -> Result<Self::View<'_>, CodecErr> {
        u64::view(bytes)
    }

    fn to_owned(view: Self::View<'_>) -> Result<Self::Owned, CodecErr> {
        <u64 as Storable>::to_owned(view).map(Self)
    }
}
