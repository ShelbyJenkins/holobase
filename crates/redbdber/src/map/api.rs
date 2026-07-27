pub trait RecordTable: Copy + 'static {
    type Key: Storable;
    type Record: Storable;
    type Identity: Copy;

    const ID: RecordIdentifier;
    const IDENTITY: Self::Identity;
}

pub trait IndexedRecordTable: RecordTable<Identity = IndexedRecordIdentity> {
    type Indexes: Copy;

    const INDEXES: Self::Indexes;
}

pub struct Index<T, V>
where
    T: RecordTable,
    V: Storable,
{
    identity: IndexMapIdentity,
    from_owned: for<'a> fn(&'a T::Record) -> &'a V,
    from_stored: for<'a> fn(&'a rkyv::Archived<T::Record>) -> &'a rkyv::Archived<V>,
}

pub struct MultimapIndex<T, V>
where
    T: RecordTable,
    V: Storable,
{
    identity: MultimapIndexMapIdentity,
    from_owned: for<'a> fn(&'a T::Record) -> &'a V,
    from_stored: for<'a> fn(&'a rkyv::Archived<T::Record>) -> &'a rkyv::Archived<V>,
}

// redb look up strings
pub struct RecordIdentity(&'static str);
pub struct IndexedRecordIdentity(&'static str);
pub struct IndexIdentity(&'static str);
pub struct MultimapIndexIdentity(&'static str);

// Conceptual expansion of:
// #[redbdber]
// struct Human {
//     #[redbdber(unique, 3)]
//     email: String,

//     #[redbdber(many, 1)]
//     created: u64,

//     #[redbdber(many, 2)]
//     updated: u64,

//     #[redbdber(payload)]
//     photo: Vec<u8>,
// }
// #[redbdber(newtype)]
// struct UserId(u64);
// and record_table!(UserId, Human, Humans, 1)
// and record_table!(UserId, Human, HumansIndexed, 1, indexes(email, created))

struct Human {
    email: String,
    created: u64,
    updated: u64,
    photo: Vec<u8>,
}

struct UserId(u64);

#[derive(Clone, Copy)]
pub struct Humans<const VERSION: u64>;

impl<const VERSION: u64> RecordTable for Humans<VERSION> {
    type Key = UserId;
    type Record = Human;

    const ID: RecordIdentifier = RecordIdentifier::new("Humans", VERSION);

    const IDENTITY: RecordIdentity = RecordIdentity::new(Self::ID);
}

#[derive(Clone, Copy)]
pub struct HumansIndexed<const VERSION: u64>;

impl<const VERSION: u64> IndexedRecordTable for HumansIndexed<VERSION> {
    type Key = UserId;
    type Record = Human;

    type Indexes = (MultimapIndex<Self, u64>, (Index<Self, String>, ()));

    const ID: RecordIdentifier = RecordIdentifier::new("HumansIndexed", VERSION);

    const INDEXES: Self::Indexes = (
        MultimapIndex {
            identity: MultimapIndexIdentity::new(Self::ID, "created"),
            from_owned: |human: &Human| &human.created,
            from_stored: |human: &rkyv::Archived<Human>| &human.created,
        },
        (
            Index {
                identity: IndexIdentity::new(Self::ID, "email"),
                from_owned: |human: &Human| &human.email,
                from_stored: |human: &rkyv::Archived<Human>| &human.email,
            },
            (),
        ),
    );

    const IDENTITY: IndexedRecordIdentity = IndexedRecordIdentity::new(Self::ID, Self::INDEXES);
}

impl<const VERSION: u64> HumansIndexed<VERSION> {
    pub const fn created(self) -> MultimapIndex<Self, u64> {
        <Self as IndexedRecordTable>::INDEXES.0
    }

    pub const fn email(self) -> Index<Self, String> {
        <Self as IndexedRecordTable>::INDEXES.1.0
    }
}

fn example_query_human_by_email(read: &ReadTransaction, email: &str) {
    let _ = HumansIndexed::<1>.email().get(read, email).unwrap();
}

fn example_query_humans_by_created(read: &ReadTransaction, created: &u64) {
    let _ = HumansIndexed::<1>.created().get(read, created).unwrap();
}
