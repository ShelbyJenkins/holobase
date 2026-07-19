//! RedbDber - Managed map API prototypes
//! =====================================
//!
//! Implements the two feasible stable-Rust forms of the managed-map API from
//! the field-selector goal. [`chained`] preserves the concise
//! `Map<K, R>::new(...).with_index(...)` declaration by carrying field policy
//! on generated marker types and erasing the enrolled catalog. [`trait_based`]
//! gives every map a nominal identity and uses trait implementations as
//! compile-time evidence that a field is managed by that map.
//!
//! Both forms use value method syntax. A Rust `const` is a value, so the goal's
//! `HUMANS::find(...)` spelling is not available; the callable spelling is
//! `HUMANS.find(...)`.

use super::{
    CodecErr, RkyvAdmitted, Schema, SchemaEntry, Storable,
    table::{MultimapTableDefinition, TableDefinition, TableErr, TableIdentity},
};
use core::{borrow::Borrow, marker::PhantomData, num::NonZeroU64};

/// One direct named field of an admitted structural record.
///
/// `M` is the generated nominal identity of the exact field. It distinguishes
/// same-typed sibling fields without owning projection behavior.
pub struct Field<R: RkyvAdmitted, V: RkyvAdmitted, M> {
    declaration_index: usize,
    entry: &'static SchemaEntry,
    from_owned: for<'a> fn(&'a R) -> &'a V,
    from_stored: for<'a> fn(&'a ::rkyv::Archived<R>) -> &'a ::rkyv::Archived<V>,
    marker: PhantomData<fn() -> M>,
}

impl<R: RkyvAdmitted, V: RkyvAdmitted, M> Field<R, V, M> {
    /// Constructs a field descriptor from generated record support code.
    ///
    /// `declaration_index` must identify the same field as both projections.
    /// Direct application construction is unsupported because inconsistent
    /// inputs can break managed-index maintenance.
    #[doc(hidden)]
    pub const fn __from_generated(
        declaration_index: usize,
        from_owned: for<'a> fn(&'a R) -> &'a V,
        from_stored: for<'a> fn(&'a ::rkyv::Archived<R>) -> &'a ::rkyv::Archived<V>,
    ) -> Self {
        let entries = match <R as RkyvAdmitted>::SCHEMA {
            Schema::Fields(entries) => entries,
            _ => panic!("field descriptor root schema must contain named fields"),
        };

        if declaration_index >= entries.len() {
            panic!("field declaration index is outside the root schema");
        }

        Self {
            declaration_index,
            entry: &entries[declaration_index],
            from_owned,
            from_stored,
            marker: PhantomData,
        }
    }

    /// Returns the field's canonical entry in its record schema.
    pub const fn entry(&self) -> &'static SchemaEntry {
        self.entry
    }

    /// Projects the field from an owned record.
    pub fn from_owned<'a>(&self, record: &'a R) -> &'a V {
        (self.from_owned)(record)
    }

    /// Projects the archived field from a stored record.
    pub fn from_stored<'a>(&self, record: &'a ::rkyv::Archived<R>) -> &'a ::rkyv::Archived<V> {
        (self.from_stored)(record)
    }
}

impl<R: RkyvAdmitted, V: RkyvAdmitted, M> Clone for Field<R, V, M> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<R: RkyvAdmitted, V: RkyvAdmitted, M> Copy for Field<R, V, M> {}

/// The physical table behavior of a managed field index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IndexCardinality {
    /// Each index key maps to at most one primary key.
    Unique,
    /// Each index key maps to a set of primary keys.
    Many,
}

impl IndexCardinality {
    const fn name(self) -> &'static str {
        match self {
            Self::Unique => "unique",
            Self::Many => "many",
        }
    }
}

mod sealed {
    pub trait Sealed {}
}

/// Compile-time index cardinality and its lookup result shape.
pub trait Cardinality: sealed::Sealed + Copy + 'static {
    /// The corresponding physical table behavior.
    const KIND: IndexCardinality;

    /// The result of looking up records through this cardinality.
    type Lookup<T>;

    #[doc(hidden)]
    fn __lookup<K, R, V>(
        primary: TableDefinition<K, R>,
        index_identity: TableIdentity,
        field_name: &'static str,
        transaction: &::redb::WriteTransaction,
        term: &V,
    ) -> Result<Self::Lookup<R>, MapErr>
    where
        K: Storable + ?Sized,
        K::Owned: Borrow<K::Input>,
        R: RkyvAdmitted + Storable<Input = R, Owned = R>,
        V: RkyvAdmitted + Storable<Input = V>;

    #[doc(hidden)]
    fn __preflight_insert<K, V>(
        index_identity: TableIdentity,
        field_name: &'static str,
        transaction: &::redb::WriteTransaction,
        term: &V,
        primary_key: &K::Input,
    ) -> Result<(), MapErr>
    where
        K: Storable + ?Sized,
        V: RkyvAdmitted + Storable<Input = V>;

    #[doc(hidden)]
    fn __insert_entry<K, V>(
        index_identity: TableIdentity,
        transaction: &::redb::WriteTransaction,
        term: &V,
        primary_key: &K::Input,
    ) -> Result<(), MapErr>
    where
        K: Storable + ?Sized,
        V: RkyvAdmitted + Storable<Input = V>;

    #[doc(hidden)]
    fn __remove_entry<K, V>(
        index_identity: TableIdentity,
        transaction: &::redb::WriteTransaction,
        term: &V,
        primary_key: &K::Input,
    ) -> Result<(), MapErr>
    where
        K: Storable + ?Sized,
        V: RkyvAdmitted + Storable<Input = V>;
}

/// A unique index returning at most one record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unique;

/// A non-unique index returning every matching record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Many;

impl sealed::Sealed for Unique {}
impl sealed::Sealed for Many {}

impl Cardinality for Unique {
    const KIND: IndexCardinality = IndexCardinality::Unique;

    type Lookup<T> = Option<T>;

    fn __lookup<K, R, V>(
        primary: TableDefinition<K, R>,
        index_identity: TableIdentity,
        field_name: &'static str,
        transaction: &::redb::WriteTransaction,
        term: &V,
    ) -> Result<Self::Lookup<R>, MapErr>
    where
        K: Storable + ?Sized,
        K::Owned: Borrow<K::Input>,
        R: RkyvAdmitted + Storable<Input = R, Owned = R>,
        V: RkyvAdmitted + Storable<Input = V>,
    {
        let primary_key = {
            let index = TableDefinition::<V, K>::new(index_identity).open(transaction)?;
            let Some(primary_key) = index.get(term)? else {
                return Ok(None);
            };

            primary_key.to_owned()?
        };

        let primary = primary.open(transaction)?;
        let Some(record) = primary.get(primary_key.borrow())? else {
            return Err(MapErr::DanglingIndex { field: field_name });
        };

        Ok(Some(record.to_owned()?))
    }

    fn __preflight_insert<K, V>(
        index_identity: TableIdentity,
        field_name: &'static str,
        transaction: &::redb::WriteTransaction,
        term: &V,
        primary_key: &K::Input,
    ) -> Result<(), MapErr>
    where
        K: Storable + ?Sized,
        V: RkyvAdmitted + Storable<Input = V>,
    {
        let index = TableDefinition::<V, K>::new(index_identity).open(transaction)?;
        let Some(existing) = index.get(term)? else {
            return Ok(());
        };

        // Replacing a record under its own primary key keeps its unique terms;
        // only a different holder of the term is a violation.
        let claimed = K::bytes(primary_key)?;
        let claimed = K::view(claimed.as_ref())?;
        if K::cmp_view(&existing.view()?, &claimed) != core::cmp::Ordering::Equal {
            return Err(MapErr::UniqueViolation { field: field_name });
        }

        Ok(())
    }

    fn __insert_entry<K, V>(
        index_identity: TableIdentity,
        transaction: &::redb::WriteTransaction,
        term: &V,
        primary_key: &K::Input,
    ) -> Result<(), MapErr>
    where
        K: Storable + ?Sized,
        V: RkyvAdmitted + Storable<Input = V>,
    {
        let mut index = TableDefinition::<V, K>::new(index_identity).open(transaction)?;
        index.insert(term, primary_key)?;
        Ok(())
    }

    fn __remove_entry<K, V>(
        index_identity: TableIdentity,
        transaction: &::redb::WriteTransaction,
        term: &V,
        _primary_key: &K::Input,
    ) -> Result<(), MapErr>
    where
        K: Storable + ?Sized,
        V: RkyvAdmitted + Storable<Input = V>,
    {
        let mut index = TableDefinition::<V, K>::new(index_identity).open(transaction)?;
        index.remove(term)?;
        Ok(())
    }
}

impl Cardinality for Many {
    const KIND: IndexCardinality = IndexCardinality::Many;

    type Lookup<T> = Vec<T>;

    fn __lookup<K, R, V>(
        primary: TableDefinition<K, R>,
        index_identity: TableIdentity,
        field_name: &'static str,
        transaction: &::redb::WriteTransaction,
        term: &V,
    ) -> Result<Self::Lookup<R>, MapErr>
    where
        K: Storable + ?Sized,
        K::Owned: Borrow<K::Input>,
        R: RkyvAdmitted + Storable<Input = R, Owned = R>,
        V: RkyvAdmitted + Storable<Input = V>,
    {
        let primary_keys = {
            let index = MultimapTableDefinition::<V, K>::new(index_identity).open(transaction)?;
            let values = index.get(term)?;
            let mut primary_keys = Vec::new();

            for primary_key in values {
                primary_keys.push(primary_key?.to_owned()?);
            }

            primary_keys
        };

        let primary = primary.open(transaction)?;
        let mut records = Vec::with_capacity(primary_keys.len());

        for primary_key in primary_keys {
            let Some(record) = primary.get(primary_key.borrow())? else {
                return Err(MapErr::DanglingIndex { field: field_name });
            };
            records.push(record.to_owned()?);
        }

        Ok(records)
    }

    fn __preflight_insert<K, V>(
        _index_identity: TableIdentity,
        _field_name: &'static str,
        _transaction: &::redb::WriteTransaction,
        _term: &V,
        _primary_key: &K::Input,
    ) -> Result<(), MapErr>
    where
        K: Storable + ?Sized,
        V: RkyvAdmitted + Storable<Input = V>,
    {
        Ok(())
    }

    fn __insert_entry<K, V>(
        index_identity: TableIdentity,
        transaction: &::redb::WriteTransaction,
        term: &V,
        primary_key: &K::Input,
    ) -> Result<(), MapErr>
    where
        K: Storable + ?Sized,
        V: RkyvAdmitted + Storable<Input = V>,
    {
        let mut index = MultimapTableDefinition::<V, K>::new(index_identity).open(transaction)?;
        index.insert(term, primary_key)?;
        Ok(())
    }

    fn __remove_entry<K, V>(
        index_identity: TableIdentity,
        transaction: &::redb::WriteTransaction,
        term: &V,
        primary_key: &K::Input,
    ) -> Result<(), MapErr>
    where
        K: Storable + ?Sized,
        V: RkyvAdmitted + Storable<Input = V>,
    {
        let mut index = MultimapTableDefinition::<V, K>::new(index_identity).open(transaction)?;
        index.remove(term, primary_key)?;
        Ok(())
    }
}

/// A managed map lookup failure.
#[derive(Debug, thiserror::Error)]
pub enum MapErr {
    /// A physical table operation failed.
    #[error(transparent)]
    Table(#[from] TableErr),
    /// A stored logical value could not be decoded.
    #[error(transparent)]
    Codec(#[from] CodecErr),
    /// The selected field is not enrolled in this chained map value.
    #[error("field {field:?} is not managed by this map")]
    UnmanagedField { field: &'static str },
    /// An index referenced a primary key with no corresponding record.
    #[error("index for field {field:?} references a missing primary record")]
    DanglingIndex { field: &'static str },
    /// A unique index already maps this term to a different primary key.
    #[error("unique index for field {field:?} already contains this value")]
    UniqueViolation { field: &'static str },
}

struct PrimaryLookup;

impl PrimaryLookup {
    fn find<K, R>(
        primary: TableDefinition<K, R>,
        transaction: &::redb::WriteTransaction,
        key: &K::Input,
    ) -> Result<Option<R>, MapErr>
    where
        K: Storable + ?Sized,
        R: RkyvAdmitted + Storable<Input = R, Owned = R>,
    {
        let primary = primary.open(transaction)?;
        primary
            .get(key)?
            .map(|record| record.to_owned().map_err(MapErr::from))
            .transpose()
    }
}

/// A goal-faithful chained map declaration.
///
/// Generated field marker types implement [`FieldIndexPolicy`], allowing one
/// `with_index` method to preserve the unique-versus-many result shape. The map
/// stores a bounded erased catalog so chaining does not change `Map<K, R>`'s
/// type. Consequently, selector ownership and result cardinality are static,
/// while enrollment of the selected field is checked against the map value at
/// runtime.
pub mod chained {
    use super::*;

    /// The number of managed fields available to `Map<K, R>` by default.
    pub const DEFAULT_INDEX_CAPACITY: usize = 32;

    /// Index policy generated for one field identity marker.
    pub trait FieldIndexPolicy {
        /// The lookup result shape declared by the field annotation.
        type Cardinality: Cardinality;

        /// The index table's version, independent of the primary map version.
        const VERSION: NonZeroU64;
    }

    #[derive(Clone, Copy)]
    struct EnrolledIndex {
        declaration_index: usize,
        cardinality: IndexCardinality,
        identity: TableIdentity,
    }

    /// A primary table and its annotation-driven managed indexes.
    pub struct Map<K, R, const CAPACITY: usize = DEFAULT_INDEX_CAPACITY>
    where
        K: Storable + ?Sized,
        R: RkyvAdmitted + Storable<Input = R, Owned = R>,
    {
        primary: TableDefinition<K, R>,
        indexes: [Option<EnrolledIndex>; CAPACITY],
        index_count: usize,
    }

    impl<K, R, const CAPACITY: usize> Map<K, R, CAPACITY>
    where
        K: Storable + ?Sized,
        R: RkyvAdmitted + Storable<Input = R, Owned = R>,
    {
        /// Creates a map whose indexes derive their namespace from this
        /// identity while retaining independent versions.
        pub const fn new(name: &str, version: u64) -> Self {
            Self {
                primary: TableDefinition::new(TableIdentity::new(name, version)),
                indexes: [None; CAPACITY],
                index_count: 0,
            }
        }

        /// Enrolls one field using the policy generated from its annotation.
        #[track_caller]
        pub const fn with_index<V, M>(mut self, field: Field<R, V, M>) -> Self
        where
            V: RkyvAdmitted + Storable<Input = V>,
            M: FieldIndexPolicy,
        {
            let mut index = 0;
            while index < self.index_count {
                let Some(enrolled) = self.indexes[index] else {
                    panic!("managed index catalog has a gap");
                };
                if enrolled.declaration_index == field.declaration_index {
                    panic!("a field may be enrolled only once per map");
                }
                index += 1;
            }

            if self.index_count == CAPACITY {
                panic!("managed index capacity exceeded");
            }

            let cardinality = <M::Cardinality as Cardinality>::KIND;
            let identity = self.primary.identity().__derive_index(
                field.entry.name,
                cardinality.name(),
                M::VERSION.get(),
            );

            self.indexes[self.index_count] = Some(EnrolledIndex {
                declaration_index: field.declaration_index,
                cardinality,
                identity,
            });
            self.index_count += 1;
            self
        }

        /// Returns the primary physical table definition.
        pub const fn primary(&self) -> &TableDefinition<K, R> {
            &self.primary
        }

        /// Returns the number of enrolled indexes.
        pub const fn index_count(&self) -> usize {
            self.index_count
        }

        /// Finds one record by primary key.
        pub fn find(
            &self,
            transaction: &::redb::WriteTransaction,
            key: &K::Input,
        ) -> Result<Option<R>, MapErr> {
            PrimaryLookup::find(self.primary, transaction, key)
        }

        /// Finds records through an enrolled field selector.
        pub fn find_by<V, M>(
            &self,
            transaction: &::redb::WriteTransaction,
            field: Field<R, V, M>,
            term: &V,
        ) -> Result<<M::Cardinality as Cardinality>::Lookup<R>, MapErr>
        where
            K::Owned: Borrow<K::Input>,
            V: RkyvAdmitted + Storable<Input = V>,
            M: FieldIndexPolicy,
        {
            let enrolled = self.indexes[..self.index_count]
                .iter()
                .flatten()
                .find(|index| index.declaration_index == field.declaration_index)
                .ok_or(MapErr::UnmanagedField {
                    field: field.entry.name,
                })?;

            debug_assert_eq!(
                enrolled.cardinality,
                <M::Cardinality as Cardinality>::KIND,
                "generated field policy must match the enrolled catalog"
            );

            M::Cardinality::__lookup(
                self.primary,
                enrolled.identity,
                field.entry.name,
                transaction,
                term,
            )
        }
    }

    impl<K, R, const CAPACITY: usize> Clone for Map<K, R, CAPACITY>
    where
        K: Storable + ?Sized,
        R: RkyvAdmitted + Storable<Input = R, Owned = R>,
    {
        fn clone(&self) -> Self {
            *self
        }
    }

    impl<K, R, const CAPACITY: usize> Copy for Map<K, R, CAPACITY>
    where
        K: Storable + ?Sized,
        R: RkyvAdmitted + Storable<Input = R, Owned = R>,
    {
    }
}

/// A trait-evidence map declaration.
///
/// A nominal identity inside the declaration's documentation-hidden support
/// module implements [`MapDefinition`] and one [`ManagedIndex`] per enrolled
/// field. No companion map struct is emitted into the user's namespace. The
/// selector marker chooses the exact trait implementation, so asking this map
/// for an unenrolled field does not compile.
///
/// Trait impls form an open set that Rust cannot enumerate, so the write path
/// walks [`MapDefinition::Indexes`] instead: a type-level tuple of zero-sized
/// [`IndexHandle`] entries whose [`IndexSet`] recursion statically visits each
/// enrolled `ManagedIndex` impl. Nothing about an index is stored at runtime.
/// The declaration macro must emit each `ManagedIndex` impl and its handle in
/// `Indexes` together: an impl without a handle would be queryable but
/// unmaintained, and tuple membership is not expressible as a bound on stable
/// Rust.
pub mod trait_based {
    use super::*;

    /// The logical types owned by one generated map identity.
    pub trait MapDefinition: Sized + 'static {
        /// The primary table key.
        type PrimaryKey: Storable + ?Sized;

        /// The stored structural record.
        type Record: RkyvAdmitted + Storable<Input = Self::Record, Owned = Self::Record>;

        /// Right-nested tuple of [`IndexHandle`] entries, starting from `()`.
        ///
        /// The [`IndexSet`] bound forces every entry to carry `ManagedIndex`
        /// evidence: each handle's recursion step requires
        /// `Self: ManagedIndex<M>`.
        type Indexes: IndexSet<Self>;

        /// The compile-time primary table identity and logical types.
        const PRIMARY: TableDefinition<Self::PrimaryKey, Self::Record>;
    }

    /// Compile-time evidence that this map manages field marker `M`.
    pub trait ManagedIndex<M>: MapDefinition {
        /// The selected field's owned value type.
        type Value: RkyvAdmitted + Storable<Input = Self::Value>;

        /// The index's lookup result shape.
        type Cardinality: Cardinality;

        /// The generated field descriptor.
        const FIELD: Field<Self::Record, Self::Value, M>;

        /// The index table's version, independent of the primary map version.
        const VERSION: NonZeroU64;

        /// The complete compile-time-derived index table identity.
        const IDENTITY: TableIdentity = Self::PRIMARY.identity().__derive_index(
            Self::FIELD.entry().name,
            <Self::Cardinality as Cardinality>::KIND.name(),
            Self::VERSION.get(),
        );
    }

    /// The type-level enrollment of one index in [`MapDefinition::Indexes`].
    ///
    /// A handle is zero-sized: every index fact lives in the corresponding
    /// [`ManagedIndex`] impl. The handle exists only so the enrolled set is a
    /// closed tuple type the write path can walk.
    pub struct IndexHandle<M> {
        marker: PhantomData<fn() -> M>,
    }

    impl<M> Clone for IndexHandle<M> {
        fn clone(&self) -> Self {
            *self
        }
    }

    impl<M> Copy for IndexHandle<M> {}

    /// Closed enumeration over a map's enrolled index tuple type.
    ///
    /// Record maintenance cannot ask Rust for "every `M` such that
    /// `D: ManagedIndex<M>`", so it recurses over this closed type instead.
    /// Each step resolves one impl statically; the whole walk monomorphizes to
    /// straight-line code with no runtime catalog.
    pub trait IndexSet<D: MapDefinition> {
        /// Checks every unique index before any table is mutated.
        #[doc(hidden)]
        fn __preflight_insert(
            transaction: &::redb::WriteTransaction,
            primary_key: &<D::PrimaryKey as Storable>::Input,
            record: &D::Record,
        ) -> Result<(), MapErr>;

        /// Adds the record's entry to every enrolled index.
        #[doc(hidden)]
        fn __insert_entries(
            transaction: &::redb::WriteTransaction,
            primary_key: &<D::PrimaryKey as Storable>::Input,
            record: &D::Record,
        ) -> Result<(), MapErr>;

        /// Removes the record's entry from every enrolled index.
        #[doc(hidden)]
        fn __remove_entries(
            transaction: &::redb::WriteTransaction,
            primary_key: &<D::PrimaryKey as Storable>::Input,
            record: &D::Record,
        ) -> Result<(), MapErr>;
    }

    impl<D: MapDefinition> IndexSet<D> for () {
        fn __preflight_insert(
            _: &::redb::WriteTransaction,
            _: &<D::PrimaryKey as Storable>::Input,
            _: &D::Record,
        ) -> Result<(), MapErr> {
            Ok(())
        }

        fn __insert_entries(
            _: &::redb::WriteTransaction,
            _: &<D::PrimaryKey as Storable>::Input,
            _: &D::Record,
        ) -> Result<(), MapErr> {
            Ok(())
        }

        fn __remove_entries(
            _: &::redb::WriteTransaction,
            _: &<D::PrimaryKey as Storable>::Input,
            _: &D::Record,
        ) -> Result<(), MapErr> {
            Ok(())
        }
    }

    impl<D, X, M> IndexSet<D> for (X, IndexHandle<M>)
    where
        D: ManagedIndex<M>,
        X: IndexSet<D>,
    {
        fn __preflight_insert(
            transaction: &::redb::WriteTransaction,
            primary_key: &<D::PrimaryKey as Storable>::Input,
            record: &D::Record,
        ) -> Result<(), MapErr> {
            X::__preflight_insert(transaction, primary_key, record)?;

            <D::Cardinality as Cardinality>::__preflight_insert::<D::PrimaryKey, D::Value>(
                D::IDENTITY,
                D::FIELD.entry.name,
                transaction,
                D::FIELD.from_owned(record),
                primary_key,
            )
        }

        fn __insert_entries(
            transaction: &::redb::WriteTransaction,
            primary_key: &<D::PrimaryKey as Storable>::Input,
            record: &D::Record,
        ) -> Result<(), MapErr> {
            X::__insert_entries(transaction, primary_key, record)?;

            <D::Cardinality as Cardinality>::__insert_entry::<D::PrimaryKey, D::Value>(
                D::IDENTITY,
                transaction,
                D::FIELD.from_owned(record),
                primary_key,
            )
        }

        fn __remove_entries(
            transaction: &::redb::WriteTransaction,
            primary_key: &<D::PrimaryKey as Storable>::Input,
            record: &D::Record,
        ) -> Result<(), MapErr> {
            X::__remove_entries(transaction, primary_key, record)?;

            <D::Cardinality as Cardinality>::__remove_entry::<D::PrimaryKey, D::Value>(
                D::IDENTITY,
                transaction,
                D::FIELD.from_owned(record),
                primary_key,
            )
        }
    }

    /// A value handle for one generated map identity.
    pub struct Map<D: MapDefinition> {
        primary: TableDefinition<D::PrimaryKey, D::Record>,
        marker: PhantomData<fn() -> D>,
    }

    impl<D: MapDefinition> Map<D> {
        /// Creates a handle from its generated compile-time definition.
        pub const fn new() -> Self {
            Self {
                primary: D::PRIMARY,
                marker: PhantomData,
            }
        }

        /// Returns the primary physical table definition.
        pub const fn primary(&self) -> &TableDefinition<D::PrimaryKey, D::Record> {
            &self.primary
        }

        /// Finds one record by primary key.
        pub fn find(
            &self,
            transaction: &::redb::WriteTransaction,
            key: &<D::PrimaryKey as Storable>::Input,
        ) -> Result<Option<D::Record>, MapErr> {
            PrimaryLookup::find(self.primary, transaction, key)
        }

        /// Inserts or replaces the record at `key`, maintaining every enrolled
        /// index. Returns the replaced record.
        ///
        /// Fails with [`MapErr::UniqueViolation`] when a unique index already
        /// maps one of the record's terms to a different primary key. Unique
        /// terms are checked before any table is mutated, but a failure after
        /// maintenance has begun can leave partial index state: abort the
        /// transaction instead of committing after any error.
        pub fn insert(
            &self,
            transaction: &::redb::WriteTransaction,
            key: &<D::PrimaryKey as Storable>::Input,
            record: &D::Record,
        ) -> Result<Option<D::Record>, MapErr> {
            <D::Indexes as IndexSet<D>>::__preflight_insert(transaction, key, record)?;

            let previous = PrimaryLookup::find(self.primary, transaction, key)?;
            if let Some(previous) = &previous {
                <D::Indexes as IndexSet<D>>::__remove_entries(transaction, key, previous)?;
            }
            <D::Indexes as IndexSet<D>>::__insert_entries(transaction, key, record)?;

            let mut primary = self.primary.open(transaction)?;
            primary.insert(key, record)?;

            Ok(previous)
        }

        /// Removes the record at `key`, maintaining every enrolled index.
        /// Returns the removed record.
        ///
        /// As with [`insert`](Self::insert), abort the transaction after any
        /// error: index maintenance may have partially completed.
        pub fn remove(
            &self,
            transaction: &::redb::WriteTransaction,
            key: &<D::PrimaryKey as Storable>::Input,
        ) -> Result<Option<D::Record>, MapErr> {
            let Some(previous) = PrimaryLookup::find(self.primary, transaction, key)? else {
                return Ok(None);
            };

            <D::Indexes as IndexSet<D>>::__remove_entries(transaction, key, &previous)?;

            let mut primary = self.primary.open(transaction)?;
            primary.remove(key)?;

            Ok(Some(previous))
        }

        /// Finds records through an index proven by `D: ManagedIndex<M>`.
        pub fn find_by<M>(
            &self,
            transaction: &::redb::WriteTransaction,
            field: Field<D::Record, <D as ManagedIndex<M>>::Value, M>,
            term: &<D as ManagedIndex<M>>::Value,
        ) -> Result<<<D as ManagedIndex<M>>::Cardinality as Cardinality>::Lookup<D::Record>, MapErr>
        where
            D: ManagedIndex<M>,
            <D::PrimaryKey as Storable>::Owned: Borrow<<D::PrimaryKey as Storable>::Input>,
        {
            debug_assert_eq!(
                field.declaration_index,
                D::FIELD.declaration_index,
                "the selector marker and managed-index descriptor must name the same field"
            );

            D::Cardinality::__lookup(
                self.primary,
                D::IDENTITY,
                D::FIELD.entry.name,
                transaction,
                term,
            )
        }
    }

    impl<D: MapDefinition> Clone for Map<D> {
        fn clone(&self) -> Self {
            *self
        }
    }

    impl<D: MapDefinition> Copy for Map<D> {}
}

mod examples {
    //! Compile-checked equivalents of the generated surface. The derive macro
    //! does not emit field selectors or index annotations yet, so this module
    //! spells out the code that those additions would generate.

    use super::*;
    use crate::redbdber;

    #[redbdber]
    struct Human {
        email: String,
        created: u64,
        updated: u64,
    }

    #[doc(hidden)]
    #[allow(non_snake_case, non_camel_case_types)]
    mod __redbdber_fields_Human {
        #[derive(Clone, Copy)]
        pub struct Fields {
            _private: (),
        }

        impl Fields {
            pub(super) const fn new() -> Self {
                Self { _private: () }
            }
        }

        pub enum __redbdber_field_email {}
        pub enum __redbdber_field_created {}
        pub enum __redbdber_field_updated {}
    }

    use __redbdber_fields_Human::{
        __redbdber_field_created, __redbdber_field_email, __redbdber_field_updated,
    };

    impl Human {
        const FIELDS: __redbdber_fields_Human::Fields = __redbdber_fields_Human::Fields::new();
    }

    #[allow(non_snake_case)]
    impl __redbdber_fields_Human::Fields {
        const fn email(self) -> Field<Human, String, __redbdber_field_email> {
            Field::__from_generated(
                0,
                |human: &Human| &human.email,
                |human: &::rkyv::Archived<Human>| &human.email,
            )
        }

        const fn created(self) -> Field<Human, u64, __redbdber_field_created> {
            Field::__from_generated(
                1,
                |human: &Human| &human.created,
                |human: &::rkyv::Archived<Human>| &human.created,
            )
        }

        const fn updated(self) -> Field<Human, u64, __redbdber_field_updated> {
            Field::__from_generated(
                2,
                |human: &Human| &human.updated,
                |human: &::rkyv::Archived<Human>| &human.updated,
            )
        }
    }

    impl chained::FieldIndexPolicy for __redbdber_field_email {
        type Cardinality = Unique;

        const VERSION: NonZeroU64 = NonZeroU64::MIN;
    }

    impl chained::FieldIndexPolicy for __redbdber_field_created {
        type Cardinality = Many;

        const VERSION: NonZeroU64 = NonZeroU64::new(2).expect("2 is nonzero");
    }

    impl chained::FieldIndexPolicy for __redbdber_field_updated {
        type Cardinality = Many;

        const VERSION: NonZeroU64 = NonZeroU64::MIN;
    }

    const CHAINED_HUMANS: chained::Map<u64, Human> = chained::Map::new("chained_humans", 1)
        .with_index(Human::FIELDS.email())
        .with_index(Human::FIELDS.created());

    #[doc(hidden)]
    #[allow(non_snake_case)]
    mod __redbdber_map_TRAIT_HUMANS {
        use super::*;

        pub(super) struct Definition;

        impl trait_based::MapDefinition for Definition {
            type PrimaryKey = u64;
            type Record = Human;
            type Indexes = (
                ((), trait_based::IndexHandle<__redbdber_field_email>),
                trait_based::IndexHandle<__redbdber_field_created>,
            );

            const PRIMARY: TableDefinition<u64, Human> =
                TableDefinition::new(TableIdentity::new("trait_humans", 1));
        }

        impl trait_based::ManagedIndex<__redbdber_field_email> for Definition {
            type Value = String;
            type Cardinality = Unique;

            const FIELD: Field<Human, String, __redbdber_field_email> = Human::FIELDS.email();
            const VERSION: NonZeroU64 = NonZeroU64::MIN;
        }

        impl trait_based::ManagedIndex<__redbdber_field_created> for Definition {
            type Value = u64;
            type Cardinality = Many;

            const FIELD: Field<Human, u64, __redbdber_field_created> = Human::FIELDS.created();
            const VERSION: NonZeroU64 = NonZeroU64::new(2).expect("2 is nonzero");
        }
    }

    const TRAIT_HUMANS: trait_based::Map<__redbdber_map_TRAIT_HUMANS::Definition> =
        trait_based::Map::new();

    fn chained_queries(
        transaction: &::redb::WriteTransaction,
        email: &String,
        created: &u64,
    ) -> Result<(), MapErr> {
        let _: Option<Human> = CHAINED_HUMANS.find(transaction, &1)?;
        let _: Option<Human> = CHAINED_HUMANS.find_by(transaction, Human::FIELDS.email(), email)?;
        let _: Vec<Human> =
            CHAINED_HUMANS.find_by(transaction, Human::FIELDS.created(), created)?;
        Ok(())
    }

    fn trait_queries(
        transaction: &::redb::WriteTransaction,
        email: &String,
        created: &u64,
    ) -> Result<(), MapErr> {
        let _: Option<Human> = TRAIT_HUMANS.find(transaction, &1)?;
        let _: Option<Human> = TRAIT_HUMANS.find_by(transaction, Human::FIELDS.email(), email)?;
        let _: Vec<Human> = TRAIT_HUMANS.find_by(transaction, Human::FIELDS.created(), created)?;
        Ok(())
    }
}
