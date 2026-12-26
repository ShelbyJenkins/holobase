//! Holobase Bench - SQLite
//! ========================
//!
//! SQLite as its documentation recommends it for each table and query, with the memory
//! that holobase has.

use crate::{data::*, store::*};
use rusqlite::{
    CachedStatement, Connection, Params, Row, StatementStatus, config::DbConfig, params,
};
use std::{
    hash::{DefaultHasher, Hash as _, Hasher},
    hint::black_box,
    path::Path,
};

pub struct Sqlite {
    pub connection: Connection,
    setup: Setup,
}

impl Sqlite {
    const FILE: &'static str = "database.sqlite";
    /// What redb takes when nothing else is set, and holobase has no setting for it.
    const CACHE_KIB: usize = 1 << 20;

    // An `INTEGER PRIMARY KEY` is the fastest key that SQLite has. `WITHOUT ROWID` saves
    // a second tree for the other keys.
    const PLAIN_USERS: &'static str = "
        CREATE TABLE plain_users (
            id INTEGER PRIMARY KEY, email TEXT NOT NULL, team INTEGER NOT NULL,
            created INTEGER NOT NULL, name TEXT NOT NULL, score INTEGER NOT NULL,
            note TEXT NOT NULL
        ) STRICT;";
    const OTHERS: &'static str = "
        CREATE TABLE users (
            id INTEGER PRIMARY KEY, email TEXT NOT NULL UNIQUE, team INTEGER NOT NULL,
            created INTEGER NOT NULL, name TEXT NOT NULL, score INTEGER NOT NULL,
            note TEXT NOT NULL
        ) STRICT;
        CREATE INDEX users_team ON users (team);
        CREATE INDEX users_created ON users (created);
        CREATE TABLE messages (
            channel INTEGER NOT NULL, number INTEGER NOT NULL, author INTEGER NOT NULL,
            text TEXT NOT NULL, PRIMARY KEY (channel, number)
        ) STRICT, WITHOUT ROWID;
        CREATE TABLE objects (
            hash BLOB PRIMARY KEY, size INTEGER NOT NULL, kind INTEGER NOT NULL
        ) STRICT, WITHOUT ROWID;";

    pub fn new(dir: &Path, setup: Setup, connections: usize) -> Self {
        let connection = Connection::open(dir.join(Self::FILE)).unwrap();
        connection.set_prepared_statement_cache_capacity(64);
        // Keeps a prepared query as it is. This build of SQLite would compile some queries
        // again for each value that is looked up.
        connection
            .set_db_config(DbConfig::SQLITE_DBCONFIG_ENABLE_QPSG, true)
            .unwrap();
        let store = Self { connection, setup };
        let cache = format!("-{}", Self::CACHE_KIB / connections);
        // Set before the file is used, it also saves the memory that connections share.
        if setup == Setup::SqliteExclusive {
            store.set("locking_mode", "exclusive");
        }
        let journal = if setup == Setup::SqliteJournal {
            "truncate"
        } else {
            "wal"
        };
        store.set("journal_mode", journal);
        store.set(
            "synchronous",
            if setup == Setup::SqliteRelaxed {
                "1"
            } else {
                "2"
            },
        );
        // Only macOS has it. holobase flushes that way there.
        store.set("fullfsync", "1");
        store.set("cache_size", &cache);
        store.set("temp_store", "2");
        if setup == Setup::SqliteMapped {
            store.set("mmap_size", "1073741824");
        }

        store
    }

    pub fn set(&self, pragma: &str, value: &str) {
        let set = format!("PRAGMA {pragma} = {value}");
        self.connection.execute_batch(&set).unwrap();
        assert_eq!(self.pragma(pragma), value, "SQLite did not accept `{set}`");
    }

    fn pragma(&self, pragma: &str) -> String {
        let text = |row: &Row<'_>| {
            let number = |_| Ok(row.get::<_, i64>(0)?.to_string());
            row.get(0).or_else(number)
        };

        self.connection
            .query_row(&format!("PRAGMA {pragma}"), [], text)
            .unwrap()
    }

    /// The version and everything that can change how fast it is.
    pub fn describe(dir: &Path) -> String {
        let store = Self::new(dir, Setup::Sqlite, 1);
        let pragmas = [
            "journal_mode",
            "synchronous",
            "fullfsync",
            "cache_size",
            "page_size",
            "wal_autocheckpoint",
            "mmap_size",
            "temp_store",
        ];
        let pragmas = pragmas.map(|pragma| format!("{pragma}={}", store.pragma(pragma)));
        let mut options = store.connection.prepare("PRAGMA compile_options").unwrap();
        let options = options
            .query_map([], |row| row.get::<_, String>(0))
            .unwrap();
        let options = Vec::from_iter(options.map(Result::unwrap));

        format!(
            "SQLite {} with {} qpsg=1\nbuilt with {} {}",
            rusqlite::version(),
            pragmas.join(" "),
            options.join(" "),
            option_env!("LIBSQLITE3_FLAGS").unwrap_or_default(),
        )
    }

    /// Prepares a query that finds its rows through a key or an index.
    pub fn lookup(&self, sql: &'static str) -> Statement<'_> {
        Statement {
            statement: self.connection.prepare_cached(sql).unwrap(),
            sql,
            scans: false,
        }
    }

    /// Prepares a query that goes through a table or an index from one end, or has to sort.
    pub fn scan(&self, sql: &'static str) -> Statement<'_> {
        let mut statement = self.lookup(sql);
        statement.scans = true;

        statement
    }

    pub fn transaction<R>(&self, begin: &'static str, work: impl FnOnce() -> R) -> R {
        self.lookup(begin).run([]);
        let result = work();
        self.lookup("COMMIT").run([]);

        result
    }

    fn read<R>(&self, read: impl FnOnce() -> R) -> R {
        self.transaction("BEGIN", read)
    }

    /// Changes one row for each item.
    fn write<T>(
        &self,
        sql: &'static str,
        items: &[T],
        change: impl Fn(&mut Statement<'_>, &T) -> usize,
    ) {
        let mut statement = self.lookup(sql);
        let mut write = || {
            items
                .iter()
                .for_each(|item| assert_eq!(change(&mut statement, item), 1))
        };
        // A statement alone is a transaction already.
        match items {
            [_] => write(),
            _ => self.transaction("BEGIN IMMEDIATE", write),
        }
    }

    fn insert_into(&self, sql: &'static str, users: &[(u64, User)]) {
        self.write(sql, users, |insert, (id, user)| {
            insert.run(params![
                *id as i64,
                user.email,
                user.team as i64,
                user.created as i64,
                user.name,
                user.score as i64,
                user.note,
            ])
        });
    }

    pub fn checkpoint(&self, mode: &str) {
        let checkpoint = format!("PRAGMA wal_checkpoint({mode})");
        let busy = self
            .connection
            .query_row(&checkpoint, [], |row| row.get::<_, i64>(0));
        assert_eq!(busy.unwrap(), 0, "something still reads the log");
    }

    fn user(row: &Row<'_>) -> rusqlite::Result<User> {
        Ok(User {
            email: row.get(0)?,
            team: row.get::<_, i64>(1)? as u64,
            created: row.get::<_, i64>(2)? as u64,
            name: row.get(3)?,
            score: row.get::<_, i64>(4)? as u64,
            note: row.get(5)?,
        })
    }

    pub fn number(row: &Row<'_>) -> rusqlite::Result<u64> {
        Ok(row.get::<_, i64>(0)? as u64)
    }
}

pub struct Statement<'connection> {
    pub statement: CachedStatement<'connection>,
    sql: &'static str,
    scans: bool,
}

impl Statement<'_> {
    pub fn run(&mut self, values: impl Params) -> usize {
        self.statement.execute(values).unwrap()
    }

    /// Reads the only row.
    pub fn one(
        &mut self,
        values: impl Params,
        read: impl FnOnce(&Row<'_>) -> rusqlite::Result<u64>,
    ) -> u64 {
        self.statement.query_row(values, read).unwrap()
    }

    /// Adds up all rows.
    pub fn each(
        &mut self,
        values: impl Params,
        mut read: impl FnMut(&Row<'_>) -> rusqlite::Result<u64>,
    ) -> u64 {
        let mut rows = self.statement.query(values).unwrap();
        let mut sum = 0;
        while let Some(row) = rows.next().unwrap() {
            sum += read(row).unwrap();
        }

        sum
    }
}

/// Checks that SQLite ran the query as it was meant to.
impl Drop for Statement<'_> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            return;
        }
        let count = |status| self.statement.get_status(status);
        let sql = self.sql;
        assert_eq!(
            count(StatementStatus::RePrepare),
            0,
            "compiled again: {sql}"
        );
        assert_eq!(count(StatementStatus::AutoIndex), 0, "had no index: {sql}");
        if !self.scans {
            assert_eq!(
                count(StatementStatus::FullscanStep),
                0,
                "read everything: {sql}"
            );
            assert_eq!(count(StatementStatus::Sort), 0, "had to sort: {sql}");
        }
    }
}

impl Store for Sqlite {
    type Tatp = Self;
    type Ycsb = Self;
    type Players = Self;

    fn create(dir: &Path, setup: Setup) -> Self {
        let store = Self::new(dir, setup, 1);
        store.connection.execute_batch(Self::PLAIN_USERS).unwrap();
        store.connection.execute_batch(Self::OTHERS).unwrap();

        store
    }

    fn open(dir: &Path, setup: Setup) -> Self {
        Self::new(dir, setup, 1)
    }

    fn add_index(dir: &Path, team: u64) -> u64 {
        let store = Self::new(dir, Setup::Sqlite, 1);
        let create = "CREATE INDEX plain_users_team ON plain_users (team)";
        store.connection.execute_batch(create).unwrap();
        Store::settle(&store);

        store
            .lookup("SELECT count(*) FROM plain_users WHERE team = ?1")
            .one([team as i64], Self::number)
    }

    fn connect(&self, threads: usize) -> Self {
        let dir = Path::new(self.connection.path().unwrap()).parent().unwrap();

        Self::new(dir, self.setup, threads)
    }

    fn finish_loading(&self) {
        // Recommended by SQLite: it looks at the tables once to choose better plans.
        self.connection.execute_batch("PRAGMA optimize").unwrap();
        // It would have to compile them again.
        self.connection.flush_prepared_statement_cache();
        self.checkpoint("TRUNCATE");
    }

    fn settle(&self) {
        // The next write starts the log again, without making its file smaller.
        self.checkpoint("RESTART");
    }

    fn insert_users(&self, users: &[(u64, User)]) {
        self.insert_into(
            "INSERT INTO users VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            users,
        );
    }

    fn insert_plain_users(&self, users: &[(u64, User)]) {
        self.insert_into(
            "INSERT INTO plain_users VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            users,
        );
    }

    fn insert_messages(&self, messages: &[((u64, u64), Message)]) {
        let sql = "INSERT INTO messages VALUES (?1, ?2, ?3, ?4)";
        self.write(sql, messages, |insert, ((channel, number), message)| {
            insert.run(params![
                *channel as i64,
                *number as i64,
                message.author as i64,
                message.text
            ])
        });
    }

    fn insert_objects(&self, objects: &[(Hash, Object)]) {
        self.write(
            "INSERT INTO objects VALUES (?1, ?2, ?3)",
            objects,
            |insert, (hash, object)| {
                insert.run(params![hash, object.size as i64, object.kind as i64])
            },
        );
    }

    fn set_teams(&self, teams: &[(u64, u64)]) {
        self.write(
            "UPDATE users SET team = ?2 WHERE id = ?1",
            teams,
            |update, (id, team)| update.run([*id as i64, *team as i64]),
        );
    }

    fn remove_users(&self, ids: &[u64]) {
        self.write("DELETE FROM users WHERE id = ?1", ids, |delete, id| {
            delete.run([*id as i64])
        });
    }

    fn users(&self, ids: &[u64]) -> u64 {
        self.read(|| self.users_apart(ids))
    }

    fn scores(&self, ids: &[u64]) -> u64 {
        let mut score = self.lookup("SELECT score FROM users WHERE id = ?1");

        self.read(|| {
            ids.iter()
                .map(|id| score.one([*id as i64], Self::number))
                .sum()
        })
    }

    fn users_apart(&self, ids: &[u64]) -> u64 {
        let mut user =
            self.lookup("SELECT email, team, created, name, score, note FROM users WHERE id = ?1");

        ids.iter()
            .map(|id| user.one([*id as i64], |row| Ok(Self::user(row)?.sum())))
            .sum()
    }

    fn users_by_email(&self, emails: &[&str]) -> u64 {
        let mut user = self
            .lookup("SELECT email, team, created, name, score, note FROM users WHERE email = ?1");

        self.read(|| {
            emails
                .iter()
                .map(|email| user.one([email], |row| Ok(Self::user(row)?.sum())))
                .sum()
        })
    }

    fn team_scores(&self, teams: &[u64]) -> u64 {
        let mut scores = self.lookup("SELECT score FROM users WHERE team = ?1");

        self.read(|| {
            teams
                .iter()
                .map(|team| scores.each([*team as i64], Self::number))
                .sum()
        })
    }

    fn newest_users(&self, times: usize) -> u64 {
        let mut newest = self.scan("SELECT email, team, created, name, score, note FROM users ORDER BY created DESC, id DESC LIMIT 20");

        self.read(|| {
            (0..times)
                .map(|_| newest.each([], |row| Ok(Self::user(row)?.sum())))
                .sum()
        })
    }

    fn newest_messages(&self, channels: &[u64]) -> u64 {
        let mut newest = self.lookup("SELECT number, author, text FROM messages WHERE channel = ?1 ORDER BY number DESC LIMIT 50");
        let mut read = |channel| {
            newest.each([channel], |row| {
                let message = black_box(Message {
                    author: row.get::<_, i64>(1)? as u64,
                    text: row.get(2)?,
                });
                Ok(Self::number(row)? + message.author + message.text.len() as u64)
            })
        };

        self.read(|| channels.iter().map(|channel| read(*channel as i64)).sum())
    }

    fn user_count(&self) -> u64 {
        self.scan("SELECT count(*) FROM users")
            .one([], Self::number)
    }

    fn score_sum(&self) -> u64 {
        self.scan("SELECT sum(score) FROM users")
            .one([], Self::number)
    }

    fn scan_users(&self) -> u64 {
        let sql = "SELECT email, team, created, name, score, note FROM users";
        self.scan(sql).each([], |row| {
            let text =
                |column| black_box(row.get_ref_unwrap(column).as_str().unwrap()).len() as u64;
            let number = |column| row.get_ref_unwrap(column).as_i64().unwrap() as u64;

            Ok(text(0) + number(1) + number(2) + text(3) + number(4) + text(5))
        })
    }

    fn scan_objects(&self, mut visit: impl FnMut(Hash, u64, u64)) {
        self.scan("SELECT hash, size, kind FROM objects ORDER BY hash")
            .each([], |row| {
                let size = row.get::<_, i64>(1)? as u64;
                let kind = row.get::<_, i64>(2)? as u64;
                visit(row.get(0)?, size, kind);
                Ok(0)
            });
    }

    fn hash_users(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        for sql in [
            "SELECT email, team, created, name, score, note, id FROM users ORDER BY id",
            "SELECT email, team, created, name, score, note, id FROM users ORDER BY email",
            "SELECT email, team, created, name, score, note, id FROM users ORDER BY team, id",
            "SELECT email, team, created, name, score, note, id FROM users ORDER BY created, id",
        ] {
            self.scan(sql).each([], |row| {
                let id = row.get::<_, i64>(6)? as u64;
                (id, Self::user(row)?).hash(&mut hasher);

                Ok(0)
            });
        }

        hasher.finish()
    }
}
