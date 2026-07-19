//! RedbDber - Managed map type prototype (v2)
//! ===========================================
//!
//! An alternative to [`v1`](super::v1) for the managed-map type shape. v1
//! composes index definitions as values accreted onto a `Map` value. v2 moves
//! every per-index fact into a trait impl keyed by the map identity and one
//! field identity, and keeps only a type-level closed enumeration of enrolled
//! indexes for the write path.
//!
//! The shape has three parts:
//!
//! - [`MapDefinition`], implemented once per declared map identity type. It
//!   fixes the primary key, the record root, the primary physical table, and
//!   the closed enrolled-index set as a type.
//! - [`ManagedIndex<M>`], implemented once per (map, field) pair. It is the
//!   single source of index evidence: physical key type, cardinality
//!   type-state, independent index version, field descriptor, and the
//!   source-value-to-key projections.
//! - [`IndexSet`], the recursion over the enrolled tuple type. Trait impls
//!   form an open set that Rust cannot enumerate, so record maintenance
//!   (insert, remove, replace) walks this closed type instead. Query dispatch
//!   does not need the tuple; it resolves directly through a
//!   `D: ManagedIndex<M>` bound from a field selector.
//!
//! Cardinality is a type-state (as in the earlier v2 draft) rather than a
//! runtime field (v1), and additionally shapes lookup results through
//! [`Cardinality::Lookup`]: a unique index yields `Option<_>` and a
//! non-unique index yields a set, with no runtime branch and no fallible
//! narrowing. [`Cardinality::KIND`] remains the runtime metadata projection
//! for open-time kind validation; it does not participate in the physical
//! name, so flipping an index's cardinality opens the same physical identity
//! and reports a kind mismatch.
//!
//! An index still stores no physical table definition: its identity is derived
//! later from the map identity, selector entry, and index version. The
//! per-(map, field) trait key means coherence enforces at most one index per
//! field per map, which the v1 value composition could not.
//!
//! Invariants owned by the map declaration macro rather than the type system:
//! a `ManagedIndex` impl and its [`IndexHandle`] entry in
//! [`MapDefinition::Indexes`] must be emitted together. An impl without a
//! handle would be queryable but unmaintained; membership of a marker in the
//! tuple type is not expressible as a bound on stable Rust.

use super::{
    CodecErr, RkyvAdmitted, Schema, SchemaEntry, Storable, table::TableDefinition,
};
use core::{marker::PhantomData, num::NonZeroU64};

/// One direct named field of an admitted structural record.
///
/// `M` is the nominal identity generated for this exact field. It distinguishes
/// same-typed sibling fields without owning any projection behavior.
pub struct Field<R: RkyvAdmitted, V: RkyvAdmitted, M> {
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
    ///
    /// This navigates to `&Archived<V>`; converting that to standalone key
    /// bytes is the consuming index's responsibility, not the selector's.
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
///
/// This is validated metadata compared at table open. It is not part of the
/// derived physical name, so changing an index between unique and non-unique
/// opens the same physical identity and reports a kind mismatch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IndexCardinality {
    /// Each index key maps to at most one primary key.
    Unique,
    /// Each index key maps to a set of primary keys.
    Many,
}

mod sealed {
    pub trait Sealed {}
}

/// Compile-time index cardinality.
///
/// Sealed to exactly [`Unique`] and [`Many`]. The type-state travels in each
/// `ManagedIndex` impl and shapes that index's lookup result through
/// [`Cardinality::Lookup`]; [`Cardinality::KIND`] is its runtime metadata
/// projection.
pub trait Cardinality: sealed::Sealed + Copy + 'static {
    /// The runtime metadata form, used for open-time kind validation.
    const KIND: IndexCardinality;

    /// The result shape of one lookup through an index of this cardinality.
    ///
    /// `T` is the primary-key payload. [`Unique`] yields `Option<T>`;
    /// [`Many`] yields `Vec<T>`, standing in for the lazy result set of the
    /// eventual transaction-bearing API.
    type Lookup<T>;

    /// Shapes matched primary keys into this cardinality's lookup result.
    ///
    /// For [`Unique`], more than one match is a broken index invariant. The
    /// prototype debug-asserts; the real API reports it as corruption rather
    /// than silently dropping matches.
    fn from_matches<T>(matches: impl Iterator<Item = T>) -> Self::Lookup<T>;
}

/// Type-state for a unique index: each index key maps to one primary key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unique;

/// Type-state for a non-unique index: each index key maps to a set of keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Many;

impl sealed::Sealed for Unique {}
impl sealed::Sealed for Many {}

impl Cardinality for Unique {
    const KIND: IndexCardinality = IndexCardinality::Unique;

    type Lookup<T> = Option<T>;

    fn from_matches<T>(mut matches: impl Iterator<Item = T>) -> Self::Lookup<T> {
        let first = matches.next();
        debug_assert!(
            matches.next().is_none(),
            "unique index produced more than one primary key for one index key"
        );
        first
    }
}

impl Cardinality for Many {
    const KIND: IndexCardinality = IndexCardinality::Many;

    type Lookup<T> = Vec<T>;

    fn from_matches<T>(matches: impl Iterator<Item = T>) -> Self::Lookup<T> {
        matches.collect()
    }
}

/// The compile-time identity of one managed map declaration.
///
/// Implemented once per declared map identity type (for example `Humans`).
/// Per-index facts do not live here; they live in that identity's
/// [`ManagedIndex`] impls. `Indexes` is the closed type-level enumeration of
/// enrolled indexes that the write path walks through [`IndexSet`].
pub trait MapDefinition: Sized + 'static {
    /// The primary table's key column root.
    type PrimaryKey: Storable + ?Sized;

    /// The structural record stored in the primary table's value column.
    type Record: RkyvAdmitted + Storable<Input = Self::Record, Owned = Self::Record>;

    /// Right-nested tuple of [`IndexHandle`] entries, starting from `()`.
    ///
    /// The [`IndexSet`] bound forces every entry to name a field this map
    /// actually indexes: each handle's recursion step requires
    /// `Self: ManagedIndex<M>`.
    type Indexes: IndexSet<Self>;

    /// The primary physical table definition.
    const PRIMARY: TableDefinition<Self::PrimaryKey, Self::Record>;
}

/// Compile-time evidence that map `Self` indexes the field identified by `M`.
///
/// Implemented once per (map, field) pair by the map declaration macro, which
/// makes trait coherence enforce at most one index per field per map. This
/// impl is the single source of the index's evidence:
///
/// - `Value` is the declared owned field type reached by `FIELD`;
/// - `Key` is the standalone physical index key root;
/// - `Cardinality` is the type-state shaping lookup results;
/// - `VERSION` is the independent physical version of the index;
/// - the two projections turn a field occurrence into an index key, with
///   `None` expressing sparse non-participation.
///
/// The physical index table identity is derived from the map identity,
/// `FIELD`'s selector entry, and `VERSION`; it is never supplied
/// independently.
pub trait ManagedIndex<M>: MapDefinition {
    /// The indexed field's declared owned type.
    type Value: RkyvAdmitted;

    /// The standalone physical index key root.
    type Key: Storable + ?Sized;

    /// Whether one index key addresses one primary key or a set.
    type Cardinality: Cardinality;

    /// The independent physical version of this index.
    const VERSION: NonZeroU64;

    /// The selected field descriptor.
    const FIELD: Field<Self::Record, Self::Value, M>;

    /// Maps an owned field occurrence to its index key input.
    ///
    /// `None` means the occurrence does not participate in the index (sparse
    /// binding). The exact-value binding returns `Some(value)` unchanged.
    fn key_from_owned<'a>(value: &'a Self::Value) -> Option<&'a <Self::Key as Storable>::Input>;

    /// Maps a stored field occurrence to an owned index key for maintenance.
    ///
    /// The prototype commits to field-only reconstruction, one of the open
    /// choices recorded in the field-selectors design document. Direct
    /// archived-key encoding may replace this pending the recorded research
    /// question; the trait method is the seam where that decision lands.
    fn key_from_stored(
        value: &::rkyv::Archived<Self::Value>,
    ) -> Result<Option<<Self::Key as Storable>::Owned>, CodecErr>;
}

/// The type-level enrollment of one index in [`MapDefinition::Indexes`].
///
/// A handle is zero-sized: all index evidence lives in the map's
/// `ManagedIndex<M>` impl. The handle exists only so the enrolled set is a
/// closed tuple type the write path can walk.
pub struct IndexHandle<M> {
    marker: PhantomData<fn() -> M>,
}

impl<M> IndexHandle<M> {
    /// Creates the enrollment handle for the field identified by `M`.
    pub const fn new() -> Self {
        Self {
            marker: PhantomData,
        }
    }
}

impl<M> Default for IndexHandle<M> {
    fn default() -> Self {
        Self::new()
    }
}

impl<M> Clone for IndexHandle<M> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<M> Copy for IndexHandle<M> {}

/// One enrolled index's declaration-time facts, as seen during closed
/// enumeration of a map's index set.
#[derive(Debug, Clone, Copy)]
pub struct IndexReport {
    /// The indexed field's canonical schema entry.
    pub field: &'static SchemaEntry,
    /// The index's runtime cardinality metadata.
    pub cardinality: IndexCardinality,
    /// The index's independent physical version.
    pub version: NonZeroU64,
}

/// Closed enumeration over a map's enrolled index tuple type.
///
/// Trait impls form an open set: Rust cannot iterate "every `M` such that
/// `D: ManagedIndex<M>`". This recursion over [`MapDefinition::Indexes`] is
/// what makes the enrolled set closed, and it is the shape record maintenance
/// will use — insert, remove, and replace recurse the same way with
/// transaction arguments in place of the visitor.
pub trait IndexSet<D: MapDefinition>: Copy + 'static {
    /// The number of enrolled indexes.
    const LEN: usize;

    /// Visits every enrolled index's declaration-time facts in enrollment
    /// order.
    fn describe(visit: &mut dyn FnMut(IndexReport));
}

impl<D: MapDefinition> IndexSet<D> for () {
    const LEN: usize = 0;

    fn describe(_: &mut dyn FnMut(IndexReport)) {}
}

impl<D, X, M> IndexSet<D> for (X, IndexHandle<M>)
where
    D: ManagedIndex<M>,
    X: IndexSet<D>,
    M: 'static,
{
    const LEN: usize = X::LEN + 1;

    fn describe(visit: &mut dyn FnMut(IndexReport)) {
        X::describe(visit);
        visit(IndexReport {
            field: D::FIELD.entry(),
            cardinality: <D::Cardinality as Cardinality>::KIND,
            version: D::VERSION,
        });
    }
}

#[cfg(test)]
mod tests {
    //! `__redbdber_fields_Human` stands in for `#[redbdber]` output, and the
    //! `Humans` impls stand in for the eventual map declaration macro's
    //! output, so the trait-evidence shape can be exercised before either
    //! macro exists.

    use super::*;
    use crate::logical::table::TableIdentity;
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

    /// The map identity a map declaration macro would generate.
    #[derive(Clone, Copy)]
    struct Humans;

    impl MapDefinition for Humans {
        type PrimaryKey = u64;
        type Record = Human;
        type Indexes = (
            ((), IndexHandle<__redbdber_field_email>),
            IndexHandle<__redbdber_field_created>,
        );

        const PRIMARY: TableDefinition<u64, Human> =
            TableDefinition::new(TableIdentity::new("v2_humans", 1));
    }

    impl ManagedIndex<__redbdber_field_email> for Humans {
        type Value = String;
        type Key = String;
        type Cardinality = Unique;

        const VERSION: NonZeroU64 = NonZeroU64::MIN;
        const FIELD: Field<Human, String, __redbdber_field_email> = Human::FIELDS.email();

        fn key_from_owned<'a>(value: &'a String) -> Option<&'a String> {
            Some(value)
        }

        fn key_from_stored(
            value: &::rkyv::Archived<String>,
        ) -> Result<Option<String>, CodecErr> {
            Ok(Some(value.as_str().to_owned()))
        }
    }

    impl ManagedIndex<__redbdber_field_created> for Humans {
        type Value = u64;
        type Key = u64;
        type Cardinality = Many;

        const VERSION: NonZeroU64 = NonZeroU64::MIN;
        const FIELD: Field<Human, u64, __redbdber_field_created> = Human::FIELDS.created();

        fn key_from_owned<'a>(value: &'a u64) -> Option<&'a u64> {
            Some(value)
        }

        fn key_from_stored(
            value: &::rkyv::Archived<u64>,
        ) -> Result<Option<u64>, CodecErr> {
            Ok(Some(value.to_native()))
        }
    }

    /// Stands in for the transaction-bearing lookup: resolves one index by
    /// field identity through the trait evidence and returns the
    /// cardinality-shaped result with no runtime branch.
    fn find_keys<D, M>(
        rows: &[(<D::PrimaryKey as Storable>::Owned, D::Record)],
        term: &<D::Key as Storable>::Input,
    ) -> <D::Cardinality as Cardinality>::Lookup<<D::PrimaryKey as Storable>::Owned>
    where
        D: ManagedIndex<M>,
        <D::Key as Storable>::Input: PartialEq,
        <D::PrimaryKey as Storable>::Owned: Clone,
    {
        D::Cardinality::from_matches(
            rows.iter()
                .filter(|(_, record)| {
                    D::key_from_owned(D::FIELD.from_owned(record)) == Some(term)
                })
                .map(|(primary_key, _)| primary_key.clone()),
        )
    }

    fn rows() -> Vec<(u64, Human)> {
        vec![
            (
                1,
                Human {
                    email: "a@b.example".to_owned(),
                    created: 7,
                    updated: 9,
                },
            ),
            (
                2,
                Human {
                    email: "c@d.example".to_owned(),
                    created: 7,
                    updated: 11,
                },
            ),
        ]
    }

    #[test]
    fn selector_names_and_projects_the_owned_field() {
        let (_, human) = &rows()[0];

        let email = Human::FIELDS.email();
        assert_eq!(email.entry().name, "email");
        assert_eq!(email.from_owned(human).as_str(), "a@b.example");

        let updated = Human::FIELDS.updated();
        assert_eq!(updated.entry().name, "updated");
        assert_eq!(*updated.from_owned(human), 9);
    }

    #[test]
    fn cardinality_shapes_the_lookup_result_without_a_runtime_branch() {
        let rows = rows();

        // The unique email index resolves to `Option`; binding the results to
        // these exact types is the point of the type-state.
        let by_email: Option<u64> =
            find_keys::<Humans, __redbdber_field_email>(&rows, &"a@b.example".to_owned());
        assert_eq!(by_email, Some(1));

        let missing: Option<u64> =
            find_keys::<Humans, __redbdber_field_email>(&rows, &"x@y.example".to_owned());
        assert_eq!(missing, None);

        // The non-unique created index resolves to a set.
        let by_created: Vec<u64> = find_keys::<Humans, __redbdber_field_created>(&rows, &7);
        assert_eq!(by_created, [1, 2]);
    }

    #[test]
    fn trait_evidence_carries_the_index_facts() {
        assert_eq!(
            <Humans as ManagedIndex<__redbdber_field_email>>::FIELD
                .entry()
                .name,
            "email"
        );
        assert_eq!(
            <<Humans as ManagedIndex<__redbdber_field_email>>::Cardinality as Cardinality>::KIND,
            IndexCardinality::Unique
        );
        assert_eq!(
            <<Humans as ManagedIndex<__redbdber_field_created>>::Cardinality as Cardinality>::KIND,
            IndexCardinality::Many
        );
        assert_eq!(Humans::PRIMARY.version(), 1);
    }

    #[test]
    fn stored_projection_reaches_the_index_key() {
        let (_, human) = &rows()[0];

        let bytes = <Human as Storable>::bytes(human).unwrap();
        let stored = <Human as Storable>::view(bytes.as_ref()).unwrap();

        let field = <Humans as ManagedIndex<__redbdber_field_email>>::FIELD;
        let key = <Humans as ManagedIndex<__redbdber_field_email>>::key_from_stored(
            field.from_stored(stored),
        )
        .unwrap();
        assert_eq!(key.as_deref(), Some("a@b.example"));
    }

    #[test]
    fn the_enrolled_index_set_is_closed_and_enumerable() {
        type HumanIndexes = <Humans as MapDefinition>::Indexes;

        assert_eq!(<HumanIndexes as IndexSet<Humans>>::LEN, 2);

        let mut reports = Vec::new();
        <HumanIndexes as IndexSet<Humans>>::describe(&mut |report| reports.push(report));

        assert_eq!(reports.len(), 2);
        assert_eq!(reports[0].field.name, "email");
        assert_eq!(reports[0].cardinality, IndexCardinality::Unique);
        assert_eq!(reports[1].field.name, "created");
        assert_eq!(reports[1].cardinality, IndexCardinality::Many);
    }
}
