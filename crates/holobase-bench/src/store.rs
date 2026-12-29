//! Holobase Bench - Store
//! =======================
//!
//! What all databases have to do. Every function does a whole batch in one
//! transaction, and those that read return a sum of what they read, so that a wrong
//! answer is noticed.

use crate::{data::*, players, tatp, ycsb};
use std::path::Path;

/// A database and how it is set up.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Setup {
    RedbBincode,
    RedbRkyv,
    Holobase,
    /// Promises what holobase does: a commit has reached the disk when it returns.
    Sqlite,
    SqliteRelaxed,
    SqliteMapped,
    SqliteExclusive,
    SqliteJournal,
}

impl Setup {
    /// Every round runs them in this order or the reverse, so holobase is between the
    /// ones it is compared with.
    pub const ALL: [Self; 8] = [
        Self::RedbBincode,
        Self::RedbRkyv,
        Self::Holobase,
        Self::Sqlite,
        Self::SqliteRelaxed,
        Self::SqliteMapped,
        Self::SqliteExclusive,
        Self::SqliteJournal,
    ];

    /// How many of them `--quick` runs.
    pub const QUICK: usize = 4;

    /// Is it redb without holobase? That only runs our own cases.
    pub const fn is_redb(self) -> bool {
        matches!(self, Self::RedbBincode | Self::RedbRkyv)
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::RedbBincode => "redb + bincode",
            Self::RedbRkyv => "redb + rkyv",
            Self::Holobase => "holobase",
            Self::Sqlite => "SQLite",
            Self::SqliteRelaxed => "SQLite relaxed",
            Self::SqliteMapped => "SQLite mapped",
            Self::SqliteExclusive => "SQLite exclusive",
            Self::SqliteJournal => "SQLite journal",
        }
    }
}

pub trait Store: Send + Sized {
    type Tatp: Runs<tatp::Transaction>;
    type Ycsb: Runs<ycsb::Operation>;
    type Players: Runs<players::Step>;

    /// Creates a database with empty tables in a folder.
    fn create(dir: &Path, setup: Setup) -> Self;

    fn open(dir: &Path, setup: Setup) -> Self;

    /// Opens a database that only has records in `plain_users`, and gives them an index by
    /// team. Returns the size of a team in it.
    fn add_index(dir: &Path, team: u64) -> u64;

    /// Another way into the same database for one of several threads. They share the
    /// memory that one alone would have.
    fn connect(&self, threads: usize) -> Self;

    /// Prepares freshly loaded tables for reading.
    fn finish_loading(&self);

    /// Does what the last writes have put off.
    fn settle(&self);

    fn insert_users(&self, users: &[(u64, User)]);
    fn insert_plain_users(&self, users: &[(u64, User)]);
    fn insert_messages(&self, messages: &[((u64, u64), Message)]);
    fn insert_objects(&self, objects: &[(Hash, Object)]);

    fn set_teams(&self, teams: &[(u64, u64)]);
    fn remove_users(&self, ids: &[u64]);

    /// Reads whole records into values of their own.
    fn users(&self, ids: &[u64]) -> u64;
    fn scores(&self, ids: &[u64]) -> u64;
    /// Reads whole records, each in a transaction of its own.
    fn users_apart(&self, ids: &[u64]) -> u64;
    fn users_by_email(&self, emails: &[&str]) -> u64;

    /// Adds up the scores of whole teams.
    fn team_scores(&self, teams: &[u64]) -> u64;
    fn newest_users(&self, times: usize) -> u64;
    fn newest_messages(&self, channels: &[u64]) -> u64;

    fn user_count(&self) -> u64;
    fn score_sum(&self) -> u64;
    /// Reads every field of every user without copying it.
    fn scan_users(&self) -> u64;
    fn scan_objects(&self, visit: impl FnMut(Hash, u64, u64));

    /// Hashes a table in the order of its key and of each index, to compare what the
    /// databases hold after a write.
    fn hash_users(&self) -> u64;
}

/// A database with the tables of a published workload, which consists of such steps.
pub trait Runs<Step>: Sized {
    /// Creates it in a folder.
    fn load(dir: &Path, setup: Setup, data: &Data) -> Self;

    /// Every step is a transaction of its own.
    fn run(&self, steps: &[Step]) -> u64;

    fn settle(&self);

    /// Hashes all tables.
    fn hash(&self) -> u64;
}

/// One round of a published workload.
pub struct Work<Step> {
    pub steps: Vec<Step>,
    pub operations: usize,
    /// Takes back what would add up over the rounds. `None` if the steps only read.
    pub undo: Option<Vec<Step>>,
}
