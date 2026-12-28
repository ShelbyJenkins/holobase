//! Holobase Bench - redb
//! ======================
//!
//! redb without holobase, as a program would use it by hand: with redb's own key types,
//! and with the indexes that holobase keeps in tables of their own. Its cache and its
//! promise at a commit are redb's defaults, as with holobase.

use crate::{data::*, store::*};
use redb::{
    Database, MultimapTable, MultimapTableDefinition, ReadTransaction, ReadableDatabase,
    ReadableMultimapTable, ReadableTable, ReadableTableMetadata, Table, TableDefinition,
    WriteTransaction,
};
use rkyv::{Archived, access, deserialize, rancor::Error, to_bytes};
use std::{
    hash::{DefaultHasher, Hash as _, Hasher},
    hint::black_box,
    marker::PhantomData,
    path::Path,
    sync::Arc,
};

/// How records become bytes and are read again.
pub trait Format: Send + 'static {
    type User<'bytes>: UserFields;

    fn user_bytes(user: &User) -> impl AsRef<[u8]>;
    fn message_bytes(message: &Message) -> impl AsRef<[u8]>;
    fn object_bytes(object: &Object) -> impl AsRef<[u8]>;

    fn user(bytes: &[u8]) -> Self::User<'_>;
    fn message(bytes: &[u8]) -> Message;
    fn object(bytes: &[u8]) -> Object;
}

/// A user as the format reads it.
pub trait UserFields {
    fn email(&self) -> &str;
    fn team(&self) -> u64;
    fn created(&self) -> u64;
    fn name(&self) -> &str;
    fn score(&self) -> u64;
    fn note(&self) -> &str;
    fn into_user(self) -> User;
}

/// Decodes the whole record on every read.
pub struct Bincode;

impl Format for Bincode {
    type User<'bytes> = User;

    fn user_bytes(user: &User) -> impl AsRef<[u8]> {
        bincode::serialize(user).unwrap()
    }

    fn message_bytes(message: &Message) -> impl AsRef<[u8]> {
        bincode::serialize(message).unwrap()
    }

    fn object_bytes(object: &Object) -> impl AsRef<[u8]> {
        bincode::serialize(object).unwrap()
    }

    fn user(bytes: &[u8]) -> User {
        bincode::deserialize(bytes).unwrap()
    }

    fn message(bytes: &[u8]) -> Message {
        bincode::deserialize(bytes).unwrap()
    }

    fn object(bytes: &[u8]) -> Object {
        bincode::deserialize(bytes).unwrap()
    }
}

/// Reads the record in place after a check of all of its bytes.
pub struct Rkyv;

impl Format for Rkyv {
    type User<'bytes> = &'bytes Archived<User>;

    fn user_bytes(user: &User) -> impl AsRef<[u8]> {
        to_bytes::<Error>(user).unwrap()
    }

    fn message_bytes(message: &Message) -> impl AsRef<[u8]> {
        to_bytes::<Error>(message).unwrap()
    }

    fn object_bytes(object: &Object) -> impl AsRef<[u8]> {
        to_bytes::<Error>(object).unwrap()
    }

    fn user(bytes: &[u8]) -> &Archived<User> {
        access::<_, Error>(bytes).unwrap()
    }

    fn message(bytes: &[u8]) -> Message {
        let message = access::<Archived<Message>, Error>(bytes).unwrap();
        deserialize::<_, Error>(message).unwrap()
    }

    fn object(bytes: &[u8]) -> Object {
        let object = access::<Archived<Object>, Error>(bytes).unwrap();
        deserialize::<_, Error>(object).unwrap()
    }
}

impl UserFields for User {
    fn email(&self) -> &str {
        &self.email
    }

    fn team(&self) -> u64 {
        self.team
    }

    fn created(&self) -> u64 {
        self.created
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn score(&self) -> u64 {
        self.score
    }

    fn note(&self) -> &str {
        &self.note
    }

    fn into_user(self) -> User {
        self
    }
}

impl UserFields for &Archived<User> {
    fn email(&self) -> &str {
        &self.email
    }

    fn team(&self) -> u64 {
        self.team.to_native()
    }

    fn created(&self) -> u64 {
        self.created.to_native()
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn score(&self) -> u64 {
        self.score.to_native()
    }

    fn note(&self) -> &str {
        &self.note
    }

    fn into_user(self) -> User {
        deserialize::<_, Error>(self).unwrap()
    }
}

pub struct Redb<F> {
    database: Arc<Database>,
    format: PhantomData<F>,
}

impl<F: Format> Redb<F> {
    const FILE: &'static str = "database.redb";

    const USERS: TableDefinition<'static, u64, &'static [u8]> = TableDefinition::new("users");
    const EMAILS: TableDefinition<'static, &'static str, u64> = TableDefinition::new("emails");
    const TEAMS: MultimapTableDefinition<'static, u64, u64> = MultimapTableDefinition::new("teams");
    const CREATED: MultimapTableDefinition<'static, u64, u64> =
        MultimapTableDefinition::new("created");
    const PLAIN_USERS: TableDefinition<'static, u64, &'static [u8]> =
        TableDefinition::new("plain_users");
    const PLAIN_TEAMS: MultimapTableDefinition<'static, u64, u64> =
        MultimapTableDefinition::new("plain_teams");
    const MESSAGES: TableDefinition<'static, (u64, u64), &'static [u8]> =
        TableDefinition::new("messages");
    const OBJECTS: TableDefinition<'static, &'static Hash, &'static [u8]> =
        TableDefinition::new("objects");

    fn new(database: Database) -> Self {
        Self {
            database: Arc::new(database),
            format: PhantomData,
        }
    }

    fn write(&self, change: impl FnOnce(&WriteTransaction)) {
        let tx = self.database.begin_write().unwrap();
        change(&tx);
        tx.commit().unwrap();
    }

    fn read(&self) -> ReadTransaction {
        self.database.begin_read().unwrap()
    }
}

/// The users and their indexes in a write transaction.
struct UserTables<'tx, F> {
    users: Table<'tx, u64, &'static [u8]>,
    emails: Table<'tx, &'static str, u64>,
    teams: MultimapTable<'tx, u64, u64>,
    created: MultimapTable<'tx, u64, u64>,
    format: PhantomData<F>,
}

impl<'tx, F: Format> UserTables<'tx, F> {
    fn open(tx: &'tx WriteTransaction) -> Self {
        Self {
            users: tx.open_table(Redb::<F>::USERS).unwrap(),
            emails: tx.open_table(Redb::<F>::EMAILS).unwrap(),
            teams: tx.open_multimap_table(Redb::<F>::TEAMS).unwrap(),
            created: tx.open_multimap_table(Redb::<F>::CREATED).unwrap(),
            format: PhantomData,
        }
    }

    fn insert(&mut self, id: u64, user: &User) {
        let bytes = F::user_bytes(user);
        assert!(self.users.insert(id, bytes.as_ref()).unwrap().is_none());
        assert!(
            self.emails
                .insert(user.email.as_str(), id)
                .unwrap()
                .is_none()
        );
        self.teams.insert(user.team, id).unwrap();
        self.created.insert(user.created, id).unwrap();
    }

    fn set_team(&mut self, id: u64, team: u64) {
        let mut user = F::user(self.users.get(id).unwrap().unwrap().value()).into_user();
        assert!(self.teams.remove(user.team, id).unwrap());
        user.team = team;
        self.teams.insert(team, id).unwrap();
        let bytes = F::user_bytes(&user);
        self.users.insert(id, bytes.as_ref()).unwrap();
    }

    fn remove(&mut self, id: u64) {
        let old = self.users.remove(id).unwrap().unwrap();
        let user = F::user(old.value());
        assert!(self.emails.remove(user.email()).unwrap().is_some());
        assert!(self.teams.remove(user.team(), id).unwrap());
        assert!(self.created.remove(user.created(), id).unwrap());
    }
}

impl<F: Format> Store for Redb<F> {
    type Tatp = Unpublished;
    type Ycsb = Unpublished;
    type Players = Unpublished;

    fn create(dir: &Path, _: Setup) -> Self {
        let store = Self::new(Database::create(dir.join(Self::FILE)).unwrap());
        store.write(|tx| {
            UserTables::<F>::open(tx);
            tx.open_table(Self::PLAIN_USERS).unwrap();
            tx.open_table(Self::MESSAGES).unwrap();
            tx.open_table(Self::OBJECTS).unwrap();
        });

        store
    }

    fn open(dir: &Path, _: Setup) -> Self {
        Self::new(Database::open(dir.join(Self::FILE)).unwrap())
    }

    fn add_index(dir: &Path, team: u64) -> u64 {
        let store = Self::open(dir, Setup::RedbBincode);
        store.write(|tx| {
            let users = tx.open_table(Self::PLAIN_USERS).unwrap();
            let mut teams = tx.open_multimap_table(Self::PLAIN_TEAMS).unwrap();
            for row in users.range(..).unwrap() {
                let (id, user) = row.unwrap();
                teams
                    .insert(F::user(user.value()).team(), id.value())
                    .unwrap();
            }
        });
        let teams = store.read().open_multimap_table(Self::PLAIN_TEAMS).unwrap();

        teams.get(team).unwrap().map(Result::unwrap).count() as u64
    }

    fn connect(&self, _: usize) -> Self {
        Self {
            database: Arc::clone(&self.database),
            format: PhantomData,
        }
    }

    fn finish_loading(&self) {}

    fn settle(&self) {}

    fn insert_users(&self, users: &[(u64, User)]) {
        self.write(|tx| {
            let mut tables = UserTables::<F>::open(tx);
            users.iter().for_each(|(id, user)| tables.insert(*id, user));
        });
    }

    fn insert_plain_users(&self, users: &[(u64, User)]) {
        self.write(|tx| {
            let mut table = tx.open_table(Self::PLAIN_USERS).unwrap();
            for (id, user) in users {
                let bytes = F::user_bytes(user);
                assert!(table.insert(id, bytes.as_ref()).unwrap().is_none());
            }
        });
    }

    fn insert_messages(&self, messages: &[((u64, u64), Message)]) {
        self.write(|tx| {
            let mut table = tx.open_table(Self::MESSAGES).unwrap();
            for (key, message) in messages {
                let bytes = F::message_bytes(message);
                assert!(table.insert(key, bytes.as_ref()).unwrap().is_none());
            }
        });
    }

    fn insert_objects(&self, objects: &[(Hash, Object)]) {
        self.write(|tx| {
            let mut table = tx.open_table(Self::OBJECTS).unwrap();
            for (hash, object) in objects {
                let bytes = F::object_bytes(object);
                assert!(table.insert(hash, bytes.as_ref()).unwrap().is_none());
            }
        });
    }

    fn set_teams(&self, teams: &[(u64, u64)]) {
        self.write(|tx| {
            let mut tables = UserTables::<F>::open(tx);
            teams
                .iter()
                .for_each(|(id, team)| tables.set_team(*id, *team));
        });
    }

    fn remove_users(&self, ids: &[u64]) {
        self.write(|tx| {
            let mut tables = UserTables::<F>::open(tx);
            ids.iter().for_each(|id| tables.remove(*id));
        });
    }

    fn users(&self, ids: &[u64]) -> u64 {
        let users = self.read().open_table(Self::USERS).unwrap();
        let user = |id| F::user(users.get(id).unwrap().unwrap().value()).into_user();

        ids.iter().map(|id| user(id).sum()).sum()
    }

    fn scores(&self, ids: &[u64]) -> u64 {
        let users = self.read().open_table(Self::USERS).unwrap();
        let score = |id| F::user(users.get(id).unwrap().unwrap().value()).score();

        ids.iter().map(score).sum()
    }

    fn users_apart(&self, ids: &[u64]) -> u64 {
        ids.iter().map(|id| self.users(&[*id])).sum()
    }

    fn users_by_email(&self, emails: &[&str]) -> u64 {
        let tx = self.read();
        let ids = tx.open_table(Self::EMAILS).unwrap();
        let users = tx.open_table(Self::USERS).unwrap();
        let user = |email| {
            let id = ids.get(email).unwrap().unwrap().value();
            F::user(users.get(id).unwrap().unwrap().value()).into_user()
        };

        emails.iter().map(|email| user(*email).sum()).sum()
    }

    fn team_scores(&self, teams: &[u64]) -> u64 {
        let tx = self.read();
        let ids = tx.open_multimap_table(Self::TEAMS).unwrap();
        let users = tx.open_table(Self::USERS).unwrap();

        teams
            .iter()
            .flat_map(|team| ids.get(team).unwrap())
            .map(|id| {
                let user = users.get(id.unwrap().value()).unwrap().unwrap();
                F::user(user.value()).score()
            })
            .sum()
    }

    fn newest_users(&self, times: usize) -> u64 {
        let tx = self.read();
        let created = tx.open_multimap_table(Self::CREATED).unwrap();
        let users = tx.open_table(Self::USERS).unwrap();
        let newest = || {
            let times = created.range(..).unwrap().rev();
            times.flat_map(|row| row.unwrap().1.rev()).take(20)
        };

        (0..times)
            .flat_map(|_| newest())
            .map(|id| {
                let user = users.get(id.unwrap().value()).unwrap().unwrap();
                F::user(user.value()).into_user().sum()
            })
            .sum()
    }

    fn newest_messages(&self, channels: &[u64]) -> u64 {
        let messages = self.read().open_table(Self::MESSAGES).unwrap();
        let newest = |channel| {
            let numbers = (channel, 0)..=(channel, u64::MAX);
            messages.range(numbers).unwrap().rev().take(50)
        };

        channels
            .iter()
            .flat_map(|channel| newest(*channel))
            .map(|message| {
                let (key, message) = message.unwrap();
                let message = black_box(F::message(message.value()));
                key.value().1 + message.author + message.text.len() as u64
            })
            .sum()
    }

    fn user_count(&self) -> u64 {
        let users = self.read().open_table(Self::USERS).unwrap();

        users.len().unwrap()
    }

    fn score_sum(&self) -> u64 {
        let users = self.read().open_table(Self::USERS).unwrap();
        let all = users.range(..).unwrap();

        all.map(|user| F::user(user.unwrap().1.value()).score())
            .sum()
    }

    fn scan_users(&self) -> u64 {
        let users = self.read().open_table(Self::USERS).unwrap();
        let all = users.range(..).unwrap();

        all.map(|user| {
            let user = user.unwrap().1;
            let user = black_box(F::user(user.value()));
            let text = user.email().len() + user.name().len() + user.note().len();
            user.team() + user.created() + user.score() + text as u64
        })
        .sum()
    }

    fn scan_objects(&self, mut visit: impl FnMut(Hash, u64, u64)) {
        let objects = self.read().open_table(Self::OBJECTS).unwrap();
        for row in objects.range(..).unwrap() {
            let (hash, object) = row.unwrap();
            let object = F::object(object.value());
            visit(*hash.value(), object.size, object.kind);
        }
    }

    fn hash_users(&self) -> u64 {
        let tx = self.read();
        let users = tx.open_table(Self::USERS).unwrap();
        let mut hasher = DefaultHasher::new();
        let mut hash = |id: u64| {
            let user = F::user(users.get(id).unwrap().unwrap().value()).into_user();
            (id, user).hash(&mut hasher);
        };
        for row in users.range(..).unwrap() {
            hash(row.unwrap().0.value());
        }
        let emails = tx.open_table(Self::EMAILS).unwrap();
        for row in emails.range(..).unwrap() {
            hash(row.unwrap().1.value());
        }
        for index in [Self::TEAMS, Self::CREATED] {
            let index = tx.open_multimap_table(index).unwrap();
            for row in index.range(..).unwrap() {
                row.unwrap().1.for_each(|id| hash(id.unwrap().value()));
            }
        }

        hasher.finish()
    }
}

/// redb alone only runs our own cases, so nobody can make one of these.
pub enum Unpublished {}

impl<Step> Runs<Step> for Unpublished {
    fn load(_: &Path, _: Setup, _: &Data) -> Self {
        unreachable!("the published cases have no set-up of redb alone")
    }

    fn run(&self, _: &[Step]) -> u64 {
        match *self {}
    }

    fn settle(&self) {
        match *self {}
    }

    fn hash(&self) -> u64 {
        match *self {}
    }
}
