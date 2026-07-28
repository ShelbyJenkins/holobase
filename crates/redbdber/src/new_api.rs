use super::*;

type IndexedValue<T, Name> = FieldValue<<T as RecordTable>::Record, Name>;

pub trait RecordTable: Copy + 'static {
    type Key: Storable;
    type Record: Storable + FieldsSchema;

    const ID: RecordIdentifier<'static>;

    /// Returns the physical name of the primary record table.
    fn physical_name() -> String {
        todo!()
    }

    /// Opens the primary record table for guarded reads.
    fn open(self, read: &::redb::ReadTransaction) -> Result<RecordReader<Self>, TableErr> {
        RecordReader::open(read)
    }
}

pub trait IndexedRecordTable: RecordTable {
    /// The record's declared indexes.
    ///
    /// A slice rather than a nested tuple lets the physical manifest be
    /// derived by walking it. Each entry is checked against the record's field
    /// declarations when constructed.
    const INDEXES: &'static [IndexSpec<Self::Record>];
}

/// One declared index, with its independently storable field type erased.
pub struct IndexSpec<Record: ?Sized> {
    name: Field<'static>,
    kind: MapKind,
    record: PhantomData<fn(&Record)>,
}

impl<Record: ?Sized> IndexSpec<Record> {
    /// Declares a unique index over the field named `Name`.
    pub const fn unique<Name>() -> Self
    where
        Record: FieldSchema<Name>,
        Name: tstr::IsTStr + ?Sized,
        FieldValue<Record, Name>: Storable,
    {
        Self {
            name: field_name::<Name>(),
            kind: MapKind::Set,
            record: PhantomData,
        }
    }

    /// Declares a non-unique index over the field named `Name`.
    pub const fn multi<Name>() -> Self
    where
        Record: FieldSchema<Name>,
        Name: tstr::IsTStr + ?Sized,
        FieldValue<Record, Name>: Storable,
    {
        Self {
            name: field_name::<Name>(),
            kind: MapKind::Map,
            record: PhantomData,
        }
    }
}

/// A primary-table operation failure.
#[derive(Debug, thiserror::Error)]
pub enum TableErr {
    #[error(transparent)]
    Codec(#[from] CodecErr),
    #[error("table operation {operation} failed: {message}")]
    Backend {
        operation: &'static str,
        message: String,
    },
}

impl TableErr {
    fn backend(operation: &'static str, error: impl core::fmt::Display) -> Self {
        Self::Backend {
            operation,
            message: error.to_string(),
        }
    }
}

/// An index operation failure.
#[derive(Debug, thiserror::Error)]
pub enum QueryErr {
    #[error(transparent)]
    Codec(#[from] CodecErr),
    #[error("index operation {operation} failed: {message}")]
    Backend {
        operation: &'static str,
        message: String,
    },
}

impl QueryErr {
    fn backend(operation: &'static str, error: impl core::fmt::Display) -> Self {
        Self::Backend {
            operation,
            message: error.to_string(),
        }
    }
}

/// An opened primary record table.
pub struct RecordReader<T: RecordTable> {
    table: ::redb::ReadOnlyTable<ValueBytes<T::Key>, ValueBytes<T::Record>>,
}

impl<T: RecordTable> RecordReader<T> {
    fn open(read: &::redb::ReadTransaction) -> Result<Self, TableErr> {
        let physical_name = T::physical_name();
        let definition = ::redb::TableDefinition::new(&physical_name);
        let table = read
            .open_table(definition)
            .map_err(|error| TableErr::backend("record open", error))?;

        Ok(Self { table })
    }

    /// Looks up a record without decoding its stored value.
    pub fn get(
        &self,
        key: &<T::Key as Storable>::Input,
    ) -> Result<Option<StorableAccess<'_, T::Record>>, TableErr> {
        let key = ValueBytes::<T::Key>::encode(key)?;
        let entry = <::redb::ReadOnlyTable<_, _> as ::redb::ReadableTable<_, _>>::get(
            &self.table,
            key.as_ref(),
        )
        .map_err(|error| TableErr::backend("record get", error))?;

        Ok(entry.map(StorableAccess::new))
    }
}

/// A unique index over `T`'s field named `Name`.
pub struct Index<T, Name>
where
    T: RecordTable,
    Name: tstr::IsTStr + ?Sized,
    T::Record: FieldSchema<Name>,
    IndexedValue<T, Name>: Storable,
{
    record: RecordIdentifier<'static>,
    table: PhantomData<fn() -> *const T>,
    field: PhantomData<fn() -> *const Name>,
}

impl<T, Name> Index<T, Name>
where
    T: RecordTable,
    Name: tstr::IsTStr + ?Sized,
    T::Record: FieldSchema<Name>,
    IndexedValue<T, Name>: Storable,
{
    pub const fn new() -> Self {
        Self {
            record: T::ID,
            table: PhantomData,
            field: PhantomData,
        }
    }

    /// Returns the persistent name of this index's field.
    pub const fn name(&self) -> Field<'static> {
        field_name::<Name>()
    }

    /// Returns the physical redb table name backing this index.
    pub fn physical_name(&self) -> String {
        todo!()
    }

    /// Opens the index once for guarded, repeated lookups.
    pub fn open(&self, read: &::redb::ReadTransaction) -> Result<IndexReader<T, Name>, QueryErr> {
        let physical_name = self.physical_name();
        let definition = ::redb::TableDefinition::new(&physical_name);
        let table = read
            .open_table(definition)
            .map_err(|error| QueryErr::backend("index open", error))?;

        Ok(IndexReader {
            table,
            field: PhantomData,
        })
    }

    /// Opens the index and reconstructs one primary key immediately.
    pub fn get_owned(
        &self,
        read: &::redb::ReadTransaction,
        key: &<IndexedValue<T, Name> as Storable>::Input,
    ) -> Result<Option<<T::Key as Storable>::Owned>, QueryErr> {
        self.open(read)?.get_owned(key)
    }
}

/// An opened unique index from field values to primary keys.
pub struct IndexReader<T, Name>
where
    T: RecordTable,
    Name: tstr::IsTStr + ?Sized,
    T::Record: FieldSchema<Name>,
    IndexedValue<T, Name>: Storable,
{
    table: ::redb::ReadOnlyTable<ValueBytes<IndexedValue<T, Name>>, ValueBytes<T::Key>>,
    field: PhantomData<fn() -> *const Name>,
}

impl<T, Name> IndexReader<T, Name>
where
    T: RecordTable,
    Name: tstr::IsTStr + ?Sized,
    T::Record: FieldSchema<Name>,
    IndexedValue<T, Name>: Storable,
{
    /// Looks up a primary key without decoding the stored value.
    pub fn get(
        &self,
        key: &<IndexedValue<T, Name> as Storable>::Input,
    ) -> Result<Option<StorableAccess<'_, T::Key>>, QueryErr> {
        let key = ValueBytes::<IndexedValue<T, Name>>::encode(key)?;
        let entry = <::redb::ReadOnlyTable<_, _> as ::redb::ReadableTable<_, _>>::get(
            &self.table,
            key.as_ref(),
        )
        .map_err(|error| QueryErr::backend("index get", error))?;

        Ok(entry.map(StorableAccess::new))
    }

    /// Reconstructs one primary key immediately.
    pub fn get_owned(
        &self,
        key: &<IndexedValue<T, Name> as Storable>::Input,
    ) -> Result<Option<<T::Key as Storable>::Owned>, QueryErr> {
        self.get(key)?
            .map(|access| access.to_owned().map_err(QueryErr::from))
            .transpose()
    }
}

/// A non-unique index over `T`'s field named `Name`.
pub struct MultimapIndex<T, Name>
where
    T: RecordTable,
    Name: tstr::IsTStr + ?Sized,
    T::Record: FieldSchema<Name>,
    IndexedValue<T, Name>: Storable,
{
    record: RecordIdentifier<'static>,
    table: PhantomData<fn() -> *const T>,
    field: PhantomData<fn() -> *const Name>,
}

impl<T, Name> MultimapIndex<T, Name>
where
    T: RecordTable,
    Name: tstr::IsTStr + ?Sized,
    T::Record: FieldSchema<Name>,
    IndexedValue<T, Name>: Storable,
{
    pub const fn new() -> Self {
        Self {
            record: T::ID,
            table: PhantomData,
            field: PhantomData,
        }
    }

    /// Returns the persistent name of this index's field.
    pub const fn name(&self) -> Field<'static> {
        field_name::<Name>()
    }

    /// Returns the physical redb multimap name backing this index.
    pub fn physical_name(&self) -> String {
        todo!()
    }

    /// Opens the index once for guarded, repeated lookups.
    pub fn open(
        &self,
        read: &::redb::ReadTransaction,
    ) -> Result<MultimapIndexReader<T, Name>, QueryErr> {
        let physical_name = self.physical_name();
        let definition = ::redb::MultimapTableDefinition::new(&physical_name);
        let table = read
            .open_multimap_table(definition)
            .map_err(|error| QueryErr::backend("index open", error))?;

        Ok(MultimapIndexReader {
            table,
            field: PhantomData,
        })
    }

    /// Opens the index and reconstructs all matching primary keys immediately.
    pub fn get_owned(
        &self,
        read: &::redb::ReadTransaction,
        key: &<IndexedValue<T, Name> as Storable>::Input,
    ) -> Result<Vec<<T::Key as Storable>::Owned>, QueryErr> {
        self.open(read)?.get_owned(key)
    }
}

/// An opened multimap index from field values to primary-key members.
pub struct MultimapIndexReader<T, Name>
where
    T: RecordTable,
    Name: tstr::IsTStr + ?Sized,
    T::Record: FieldSchema<Name>,
    IndexedValue<T, Name>: Storable,
{
    table: ::redb::ReadOnlyMultimapTable<ValueBytes<IndexedValue<T, Name>>, ValueBytes<T::Key>>,
    field: PhantomData<fn() -> *const Name>,
}

impl<T, Name> MultimapIndexReader<T, Name>
where
    T: RecordTable,
    Name: tstr::IsTStr + ?Sized,
    T::Record: FieldSchema<Name>,
    IndexedValue<T, Name>: Storable,
{
    /// Returns a lazy iterator over matching primary-key members.
    pub fn get(
        &self,
        key: &<IndexedValue<T, Name> as Storable>::Input,
    ) -> Result<MultimapValues<'_, T::Key>, QueryErr> {
        let key = ValueBytes::<IndexedValue<T, Name>>::encode(key)?;
        let members = <::redb::ReadOnlyMultimapTable<_, _> as ::redb::ReadableMultimapTable<
            _,
            _,
        >>::get(&self.table, key.as_ref())
        .map_err(|error| QueryErr::backend("index get", error))?;

        Ok(MultimapValues { members })
    }

    /// Reconstructs all matching primary keys immediately.
    pub fn get_owned(
        &self,
        key: &<IndexedValue<T, Name> as Storable>::Input,
    ) -> Result<Vec<<T::Key as Storable>::Owned>, QueryErr> {
        self.get(key)?
            .map(|member| member?.to_owned().map_err(QueryErr::from))
            .collect()
    }
}

/// A lazy guarded iterator over multimap members.
pub struct MultimapValues<'reader, S: Storable> {
    members: ::redb::MultimapValue<'reader, ValueBytes<S>>,
}

impl<'reader, S: Storable> Iterator for MultimapValues<'reader, S> {
    type Item = Result<KeyAccess<'reader, S>, QueryErr>;

    fn next(&mut self) -> Option<Self::Item> {
        self.members.next().map(|member| {
            member
                .map(KeyAccess::new)
                .map_err(|error| QueryErr::backend("index member", error))
        })
    }
}

impl<S: Storable> DoubleEndedIterator for MultimapValues<'_, S> {
    fn next_back(&mut self) -> Option<Self::Item> {
        self.members.next_back().map(|member| {
            member
                .map(KeyAccess::new)
                .map_err(|error| QueryErr::backend("index member", error))
        })
    }
}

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

// Eager witnesses, as with `assert_admitted`. The renderer and comparator
// re-check the constraints they consume, while these non-generic checks make a
// malformed complete declaration a `cargo check` error at the record.
const _: () = {
    assert_unique_field_names::<Human>();
    assert_field_count::<Human, 4>();
    assert_compared_field_count::<Human, 3>();

    assert_field_at::<Human, TS!(created), 0, true>();
    assert_field_at::<Human, TS!(updated), 1, true>();
    assert_field_at::<Human, TS!(email), 2, true>();
    assert_field_at::<Human, TS!(photo), 3, false>();
};

impl SchemaId for Human {
    fn write_schema_id(output: &mut String) {
        Fields::<Human>::write_schema_id(output)
    }
}

// The admission contract. `#[redbdber]` emits this from the field types; every
// reachable type must be admitted onto the direct rkyv path.
unsafe impl RkyvAdmitted for Human {
    const STRUCTURE_CHECK: () = {
        assert_admitted::<u64>();
        assert_admitted::<String>();
        assert_admitted::<Vec<u8>>();
    };
}

const _: () = assert_admitted::<Human>();

// The comparator, emitted straight-line in declared order. Each operation is
// bound to its descriptor position, role, value type, and archived projection.
// `photo` is a payload, so it is absent.
impl ArchivedOrd for Human {
    fn cmp_archived_field(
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
}

impl Storable for Human {
    type Input = Human;
    type Owned = Human;
    type View<'a> = &'a ::rkyv::Archived<Human>;
    type Bytes<'a> = ::rkyv::util::AlignedVec;

    fn cmp_view(left: &Self::View<'_>, right: &Self::View<'_>) -> core::cmp::Ordering {
        <Self as ArchivedOrd>::cmp_archived_field(left, right)
    }

    fn bytes(value: &Self::Input) -> Result<Self::Bytes<'_>, CodecErr> {
        const { assert_admitted::<Human>() };

        ::rkyv::to_bytes::<::rkyv::rancor::Error>(value)
            .map_err(|error| CodecErr::new(CodecPhase::Bytes, error.to_string()))
    }

    fn view(bytes: &[u8]) -> Result<Self::View<'_>, CodecErr> {
        const { assert_admitted::<Human>() };

        ::rkyv::access::<::rkyv::Archived<Human>, ::rkyv::rancor::Error>(bytes)
            .map_err(|error| CodecErr::new(CodecPhase::View, error.to_string()))
    }

    fn to_owned(view: Self::View<'_>) -> Result<Self::Owned, CodecErr> {
        ::rkyv::deserialize::<Human, ::rkyv::rancor::Error>(view)
            .map_err(|error| CodecErr::new(CodecPhase::ToOwned, error.to_string()))
    }
}

impl ArchivedView for Human {
    fn as_archived<'view>(view: Self::View<'view>) -> &'view ::rkyv::Archived<Self> {
        view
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

// The native floor, ported from `logical::native` against the new traits.
// `logical_new::native` is still commented out of the module tree, so these
// live here until it is ported wholesale; the bodies below are the prior
// implementations, not new ones.
//
// One deliberate difference: `logical::native` gave `Vec<u8>` two schemas, a
// `bytes` leaf as a standalone root and `(u8)` as a nested archived field. A
// type now names exactly one shape, so it is always `(u8)`.

macro_rules! native_scalar {
    ($($t:ty => $token:ty),* $(,)?) => {
        $(
            impl SchemaId for $t {
                fn write_schema_id(output: &mut String) {
                    Leaf::<$token>::write_schema_id(output)
                }
            }

            impl Storable for $t {
                type Input = $t;
                type Owned = $t;
                type View<'a> = $t;
                type Bytes<'a> = [u8; ::core::mem::size_of::<$t>()];

                fn cmp_view(
                    left: &Self::View<'_>,
                    right: &Self::View<'_>,
                ) -> core::cmp::Ordering {
                    left.cmp(right)
                }

                fn fixed_width() -> Option<usize> {
                    Some(::core::mem::size_of::<$t>())
                }

                fn bytes(value: &Self::Input) -> Result<Self::Bytes<'_>, CodecErr> {
                    Ok((*value).to_le_bytes())
                }

                fn view(bytes: &[u8]) -> Result<Self::View<'_>, CodecErr> {
                    let array: Self::Bytes<'_> = bytes.try_into().map_err(|_| {
                        CodecErr::new(
                            CodecPhase::View,
                            format!(
                                "expected {} bytes, got {}",
                                ::core::mem::size_of::<$t>(),
                                bytes.len(),
                            ),
                        )
                    })?;

                    Ok(<$t>::from_le_bytes(array))
                }

                fn to_owned(view: Self::View<'_>) -> Result<Self::Owned, CodecErr> {
                    Ok(view)
                }
            }

            unsafe impl RkyvAdmitted for $t {
                const STRUCTURE_CHECK: () = {};
            }

            impl ArchivedOrd for $t {
                fn cmp_archived_field(
                    left: &::rkyv::Archived<Self>,
                    right: &::rkyv::Archived<Self>,
                ) -> core::cmp::Ordering {
                    left.cmp(right)
                }
            }

            const _: () = assert_admitted::<$t>();
        )*
    };
}

native_scalar!(u64 => TS!(u64), u8 => TS!(u8));

// `String` and `str` are both stored as a `str`; only the input ownership
// differs. `Input = str` is what lets a caller pass `&str` to an index lookup.

impl SchemaId for String {
    fn write_schema_id(output: &mut String) {
        Leaf::<TS!(string)>::write_schema_id(output)
    }
}

impl Storable for String {
    type Input = str;
    type Owned = String;
    type View<'a> = &'a str;
    type Bytes<'a> = &'a str;

    fn cmp_view(left: &Self::View<'_>, right: &Self::View<'_>) -> core::cmp::Ordering {
        (*left).cmp(*right)
    }

    fn bytes(value: &Self::Input) -> Result<Self::Bytes<'_>, CodecErr> {
        Ok(value)
    }

    fn view(bytes: &[u8]) -> Result<Self::View<'_>, CodecErr> {
        ::core::str::from_utf8(bytes)
            .map_err(|error| CodecErr::new(CodecPhase::View, error.to_string()))
    }

    fn to_owned(view: Self::View<'_>) -> Result<Self::Owned, CodecErr> {
        Ok(view.to_owned())
    }
}

unsafe impl RkyvAdmitted for String {
    const STRUCTURE_CHECK: () = {};
}

impl ArchivedOrd for String {
    fn cmp_archived_field(
        left: &::rkyv::Archived<Self>,
        right: &::rkyv::Archived<Self>,
    ) -> core::cmp::Ordering {
        left.as_str().cmp(right.as_str())
    }
}

const _: () = assert_admitted::<String>();

// `Vec<T>` is admitted as a reachable archived field for any admitted `T`.
// Only `Vec<u8>` carries a standalone root codec, as raw bytes.

impl<T: SchemaId> SchemaId for Vec<T> {
    fn write_schema_id(output: &mut String) {
        Sequence::<T>::write_schema_id(output)
    }
}

impl Storable for Vec<u8> {
    type Input = [u8];
    type Owned = Vec<u8>;
    type View<'a> = &'a [u8];
    type Bytes<'a> = &'a [u8];

    fn cmp_view(left: &Self::View<'_>, right: &Self::View<'_>) -> core::cmp::Ordering {
        (*left).cmp(*right)
    }

    fn bytes(value: &Self::Input) -> Result<Self::Bytes<'_>, CodecErr> {
        Ok(value)
    }

    fn view(bytes: &[u8]) -> Result<Self::View<'_>, CodecErr> {
        Ok(bytes)
    }

    fn to_owned(view: Self::View<'_>) -> Result<Self::Owned, CodecErr> {
        Ok(view.to_owned())
    }
}

unsafe impl<T: RkyvAdmitted> RkyvAdmitted for Vec<T> {
    const STRUCTURE_CHECK: () = {
        assert_admitted::<T>();
    };
}

impl<T: ArchivedOrd> ArchivedOrd for Vec<T> {
    fn cmp_archived_field(
        left: &::rkyv::Archived<Self>,
        right: &::rkyv::Archived<Self>,
    ) -> core::cmp::Ordering {
        let mut left = left.iter();
        let mut right = right.iter();

        loop {
            match (left.next(), right.next()) {
                (Some(left), Some(right)) => {
                    let order = T::cmp_archived_field(left, right);
                    if order != core::cmp::Ordering::Equal {
                        return order;
                    }
                }
                (Some(_), None) => return core::cmp::Ordering::Greater,
                (None, Some(_)) => return core::cmp::Ordering::Less,
                (None, None) => return core::cmp::Ordering::Equal,
            }
        }
    }
}

const _: () = assert_admitted::<Vec<u8>>();
