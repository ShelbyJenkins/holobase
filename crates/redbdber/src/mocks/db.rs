//! RedbDber - Database API type whiteboard
//! =======================================
//!
//! Contrasts the underlying type shapes available for named databases, table
//! registration, and discoverable table accessors.

use core::marker::PhantomData;
use tstr::{IsTStr, TS};

pub struct MockStorage;
pub struct Humans;
pub struct OtherTables;

pub type MockDatabaseName = TS!(mock_db);
pub type MockTableSet = (Humans, (OtherTables, ()));

/// The macro generates a distinct database, read session, and read handle for
/// every declaration.
///
/// ```ignore
/// #[redbdber::database(HUMANS, OTHER_TABLES)]
/// mod db {}
///
/// let database = db::open(path)?;
/// let read = database.read()?;
/// let human = read.humans().email(email)?;
/// ```
pub mod generated_nominal_handles {
    use super::*;

    pub struct Database {
        storage: MockStorage,
        name: PhantomData<fn() -> *const MockDatabaseName>,
    }

    pub struct Read<'database> {
        database: &'database Database,
    }

    pub struct HumansRead<'read> {
        storage: &'read MockStorage,
    }

    pub struct OtherTablesRead<'read> {
        storage: &'read MockStorage,
    }
}

/// One schema-owned generic facade receives inherent implementations for exact
/// database and table specializations.
///
/// ```ignore
/// type AppDatabase = Database<TS!(app_db), (Humans, (OtherTables, ()))>;
///
/// let database: AppDatabase = open(path)?;
/// let human = database.read()?.humans().email(email)?;
/// ```
pub mod schema_owned_generic_facades {
    use super::*;

    pub struct Database<Name: IsTStr + ?Sized, Tables> {
        storage: MockStorage,
        name: PhantomData<fn() -> *const Name>,
        tables: PhantomData<fn() -> Tables>,
    }

    pub struct Read<'database, Name: IsTStr + ?Sized, Tables> {
        database: &'database Database<Name, Tables>,
    }

    pub struct TableRead<'read, Table> {
        storage: &'read MockStorage,
        table: PhantomData<fn() -> Table>,
    }

    pub type MockDatabase = Database<MockDatabaseName, MockTableSet>;
    pub type MockRead<'database> = Read<'database, MockDatabaseName, MockTableSet>;
    pub type MockHumansRead<'read> = TableRead<'read, Humans>;
}

/// Registration and index capabilities are structural type arguments. Queries
/// select typed tables and fields instead of relying on generated named methods.
///
/// ```ignore
/// const DATABASE: Definition<TS!(app_db), (HumansTable, ())> = Definition::new();
///
/// let database = DATABASE.open(path)?;
/// let humans = database.read()?.table(HUMANS)?;
/// let human = humans.index(Human::EMAIL).get(email)?;
/// ```
pub mod structural_capabilities {
    use super::*;

    pub struct Definition<Name: IsTStr + ?Sized, Tables> {
        name: PhantomData<fn() -> *const Name>,
        tables: PhantomData<fn() -> Tables>,
    }

    pub struct Database<Definition> {
        storage: MockStorage,
        definition: PhantomData<fn() -> Definition>,
    }

    pub struct Read<'database, Definition> {
        database: &'database Database<Definition>,
    }

    pub struct Table<Name: IsTStr + ?Sized, Record, const VERSION: u64, Indexes> {
        name: PhantomData<fn() -> *const Name>,
        record: PhantomData<fn() -> Record>,
        indexes: PhantomData<fn() -> Indexes>,
    }

    pub struct Field<Record, Name: IsTStr + ?Sized> {
        record: PhantomData<fn() -> Record>,
        name: PhantomData<fn() -> *const Name>,
    }

    pub struct Unique<Field>(PhantomData<fn() -> Field>);
    pub struct Multi<Field>(PhantomData<fn() -> Field>);

    pub struct Human;

    pub type Email = Field<Human, TS!(email)>;
    pub type Created = Field<Human, TS!(created)>;
    pub type HumansIndexes = (Unique<Email>, (Multi<Created>, ()));
    pub type HumansTable = Table<TS!(humans), Human, 1, HumansIndexes>;
    pub type MockDefinition = Definition<MockDatabaseName, (HumansTable, ())>;
    pub type MockDatabase = Database<MockDefinition>;
}

/// Library-owned generic database types gain named accessors through local
/// extension traits rather than inherent implementations.
///
/// ```ignore
/// use app_database::HumansAccess as _;
///
/// let database: Database<TS!(app_db), MockTableSet> = open(path)?;
/// let human = database.read()?.humans().email(email)?;
/// ```
pub mod extension_trait_accessors {
    use super::*;

    pub struct Database<Name: IsTStr + ?Sized, Tables> {
        storage: MockStorage,
        name: PhantomData<fn() -> *const Name>,
        tables: PhantomData<fn() -> Tables>,
    }

    pub struct Read<'database, Name: IsTStr + ?Sized, Tables> {
        database: &'database Database<Name, Tables>,
    }

    pub struct HumansRead<'read> {
        storage: &'read MockStorage,
    }

    pub trait HumansAccess<'read> {
        type Output;

        fn humans(&'read self) -> Self::Output;
    }

    pub type MockDatabase = Database<MockDatabaseName, MockTableSet>;
    pub type MockRead<'database> = Read<'database, MockDatabaseName, MockTableSet>;
}
