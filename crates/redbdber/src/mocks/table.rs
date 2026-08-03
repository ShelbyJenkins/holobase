//! RedbDber - Table API type whiteboard
//! ====================================
//!
//! Contrasts table identity and index-accessor shapes. Each option includes the
//! public call shape it is intended to support without committing to behavior.

use core::marker::PhantomData;
use tstr::{IsTStr, TS};

pub struct MockReadTransaction;
pub struct Unique;
pub struct Multi;

pub type HumansName = TS!(humans);
pub type EmailName = TS!(email);
pub type CreatedName = TS!(created);

pub struct UniqueIndex<Table, Name: IsTStr + ?Sized>(
    PhantomData<fn() -> (*const Table, *const Name)>,
);

pub struct MultiIndex<Table, Name: IsTStr + ?Sized>(
    PhantomData<fn() -> (*const Table, *const Name)>,
);

/// Every table is a distinct generated ZST. Its inherent methods provide the
/// most direct discovery, but each table adds a nominal type to the schema.
///
/// ```ignore
/// let table = Humans::<1>.open(read)?;
/// let human = Humans::<1>.email().open(read)?.get(email)?;
/// let humans = Humans::<1>.created().open(read)?.get(created)?;
/// ```
pub mod named_table_zst {
    use super::*;

    pub struct Human;
    pub struct Humans<const VERSION: u64>;

    pub type Email<const VERSION: u64> = UniqueIndex<Humans<VERSION>, EmailName>;
    pub type Created<const VERSION: u64> = MultiIndex<Humans<VERSION>, CreatedName>;
}

/// One generic table const is combined with typed field tokens generated on the
/// record. The table has no nominal type, but index discovery starts at Human.
///
/// ```ignore
/// let table = HUMANS.open(read)?;
/// let human = HUMANS.index(Human::EMAIL).open(read)?.get(email)?;
/// let humans = HUMANS.index(Human::CREATED).open(read)?.get(created)?;
/// ```
pub mod structural_field_tokens {
    use super::*;

    pub struct Human;

    pub struct Table<Key, Record, Name: IsTStr + ?Sized, const VERSION: u64>(
        PhantomData<fn() -> (Key, Record, *const Name)>,
    );

    pub struct Field<Record, Name: IsTStr + ?Sized, Kind>(
        PhantomData<fn() -> (Record, *const Name, Kind)>,
    );

    pub type Humans = Table<u64, Human, HumansName, 1>;
    pub type Email = Field<Human, EmailName, Unique>;
    pub type Created = Field<Human, CreatedName, Multi>;

    pub const HUMANS: Humans = Table(PhantomData);

    impl Human {
        pub const EMAIL: Email = Field(PhantomData);
        pub const CREATED: Created = Field(PhantomData);
    }
}

/// The schema macro owns one generic table facade and adds inherent methods for
/// exact specializations. Tables remain aliases and consts rather than nominal
/// per-table structs.
///
/// ```ignore
/// let table = HUMANS.open(read)?;
/// let human = HUMANS.email().open(read)?.get(email)?;
/// let humans = HUMANS.created().open(read)?.get(created)?;
/// ```
pub mod schema_owned_generic_facade {
    use super::*;

    pub struct Human;

    pub struct Table<Key, Record, Name: IsTStr + ?Sized, const VERSION: u64>(
        PhantomData<fn() -> (Key, Record, *const Name)>,
    );

    pub type Humans<const VERSION: u64> = Table<u64, Human, HumansName, VERSION>;
    pub type Email<const VERSION: u64> = UniqueIndex<Humans<VERSION>, EmailName>;
    pub type Created<const VERSION: u64> = MultiIndex<Humans<VERSION>, CreatedName>;

    pub const HUMANS: Humans<1> = Table(PhantomData);
}

/// A library-owned generic table receives generated methods through a local
/// extension trait. The trait can live in a generated prelude, but it must be
/// in scope for method lookup.
///
/// ```ignore
/// use app_tables::HumansIndexes as _;
///
/// let table = HUMANS.open(read)?;
/// let human = HUMANS.email().open(read)?.get(email)?;
/// let humans = HUMANS.created().open(read)?.get(created)?;
/// ```
pub mod extension_trait_accessors {
    use super::*;

    pub struct Human;

    pub struct Table<Key, Record, Name: IsTStr + ?Sized, const VERSION: u64>(
        PhantomData<fn() -> (Key, Record, *const Name)>,
    );

    pub type Humans = Table<u64, Human, HumansName, 1>;
    pub const HUMANS: Humans = Table(PhantomData);

    pub trait HumansIndexes: Sized {
        fn email(self) -> UniqueIndex<Self, EmailName>;

        fn created(self) -> MultiIndex<Self, CreatedName>;
    }
}

/// A generated module is the discovery namespace. It exposes a generic table
/// const and typed index consts without generating a table-specific struct.
///
/// ```ignore
/// let table = HUMANS.open(read)?;
/// let human = humans::EMAIL.open(read)?.get(email)?;
/// let humans = humans::CREATED.open(read)?.get(created)?;
/// ```
pub mod generated_table_namespace {
    use super::*;

    pub mod humans {
        use super::*;

        pub struct Human;

        pub struct Table<Key, Record, Name: IsTStr + ?Sized, const VERSION: u64>(
            PhantomData<fn() -> (Key, Record, *const Name)>,
        );

        pub struct UniqueIndex<Table, Name: IsTStr + ?Sized>(
            PhantomData<fn() -> (*const Table, *const Name)>,
        );

        pub struct MultiIndex<Table, Name: IsTStr + ?Sized>(
            PhantomData<fn() -> (*const Table, *const Name)>,
        );

        pub type Definition = Table<u64, Human, HumansName, 1>;
        pub type Email = UniqueIndex<Definition, EmailName>;
        pub type Created = MultiIndex<Definition, CreatedName>;

        pub const TABLE: Definition = Table(PhantomData);
        pub const EMAIL: Email = UniqueIndex(PhantomData);
        pub const CREATED: Created = MultiIndex(PhantomData);
    }

    pub use humans::TABLE as HUMANS;
}

/// The table stays a generic public const while a schema-owned generic read
/// facade receives the discoverable index methods. The same facade can be
/// returned by the database API without exposing transaction plumbing.
///
/// ```ignore
/// let humans = HUMANS.read(read)?;
/// let human = humans.email(email)?;
/// let matching = humans.created(created)?;
///
/// let human = database.read()?.humans().email(email)?;
/// ```
pub mod transaction_bound_facade {
    use super::*;

    pub struct Human;

    pub struct Table<Key, Record, Name: IsTStr + ?Sized, const VERSION: u64>(
        PhantomData<fn() -> (Key, Record, *const Name)>,
    );

    pub struct TableRead<'read, Definition> {
        transaction: &'read MockReadTransaction,
        definition: PhantomData<fn() -> Definition>,
    }

    pub type Humans = Table<u64, Human, HumansName, 1>;
    pub type HumansRead<'read> = TableRead<'read, Humans>;

    pub const HUMANS: Humans = Table(PhantomData);
}
