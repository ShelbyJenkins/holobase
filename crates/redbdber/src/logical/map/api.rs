pub trait RecordTable: Copy + 'static {
    type Key: Storable;
    type Record: Storable;
    type Indexes: Copy;

    const IDENTITY: RecordMapIdentity;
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

impl<T, V> Clone for Index<T, V>
where
    T: RecordTable,
    V: Storable,
{
    fn clone(&self) -> Self {
        *self
    }
}

impl<T, V> Copy for Index<T, V>
where
    T: RecordTable,
    V: Storable,
{
}

impl<T, V> Clone for MultimapIndex<T, V>
where
    T: RecordTable,
    V: Storable,
{
    fn clone(&self) -> Self {
        *self
    }
}

impl<T, V> Copy for MultimapIndex<T, V>
where
    T: RecordTable,
    V: Storable,
{
}

#[redbdber]
struct Human {
    #[redbdber(unique, 3)]
    email: String,

    #[redbdber(many, 1)]
    created: u64,

    #[redbdber(many, 2)]
    updated: u64,

    #[redbdber(payload)]
    photo: Vec<u8>,
}

#[redbdber(newtype)]
struct UserId(u64);

record_table!(UserId, Human, "humans", 1, indexes(email, created),);

// Conceptual expansion of record_table!(...):

#[derive(Clone, Copy)]
struct Humans;

impl RecordTable for Humans {
    type Key = UserId;
    type Record = Human;

    type Indexes = (MultimapIndex<Self, u64>, (Index<Self, String>, ()));

    const IDENTITY: RecordMapIdentity = RecordMapIdentity::new("humans", 1);

    const INDEXES: Self::Indexes = (
        MultimapIndex {
            identity: MultimapIndexMapIdentity::new(Self::IDENTITY, "created"),
            from_owned: |human: &Human| &human.created,
            from_stored: |human: &rkyv::Archived<Human>| &human.created,
        },
        (
            Index {
                identity: IndexMapIdentity::new(Self::IDENTITY, "email"),
                from_owned: |human: &Human| &human.email,
                from_stored: |human: &rkyv::Archived<Human>| &human.email,
            },
            (),
        ),
    );
}

impl Humans {
    pub const fn created(self) -> MultimapIndex<Self, u64> {
        <Self as RecordTable>::INDEXES.0
    }

    pub const fn email(self) -> Index<Self, String> {
        <Self as RecordTable>::INDEXES.1.0
    }
}

fn example_query_human_by_email(read: &ReadTransaction, email: &str) {
    let _ = Humans.email().get(read, email).unwrap();
}

fn example_query_humans_by_created(read: &ReadTransaction, created: &u64) {
    let _ = Humans.created().get(read, created).unwrap();
}

// Application-authored table-specific behavior is now possible.

impl Humans {
    fn custom_operation(self, read: &ReadTransaction) {
        // ...
    }
}
