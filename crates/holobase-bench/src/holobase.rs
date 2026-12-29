//! Holobase Bench - holobase
//! ==========================

use crate::{data::*, players, store::*, tatp, ycsb};
use holobase::{database, logical::TableErr, record_table};
use std::{
    hash::{DefaultHasher, Hash as _, Hasher},
    hint::black_box,
    path::Path,
    sync::Arc,
};

record_table!(u64, User, pub Users, 1, indexes(unique email, many team, many created));
record_table!(u64, User, pub PlainUsers, 1);
record_table!((u64, u64), Message, pub Messages, 1);
record_table!([u8; 32], Object, pub Objects, 1);

database! {
    pub App<1> {
        users: Users<1>,
        plain_users: PlainUsers<1>,
        messages: Messages<1>,
        objects: Objects<1>,
    }
}

/// `plain_users` as a later version of a program declares them.
mod indexed {
    use super::*;

    record_table!(u64, User, pub PlainUsers, 1, indexes(many team));

    database! {
        pub App<1> {
            plain_users: PlainUsers<1>,
        }
    }
}

pub struct Holobase(Arc<App>);

impl Holobase {
    const FILE: &'static str = "database.redb";

    pub fn describe() -> String {
        let version = |name| {
            let mut lock = include_str!("../Cargo.lock").lines();
            lock.find(|line| *line == format!("name = \"{name}\""))
                .unwrap();
            lock.next().unwrap()
        };

        format!(
            "holobase with redb, {}, beside redb alone with bincode, {}, and rkyv, {}",
            version("redb"),
            version("bincode"),
            version("rkyv"),
        )
    }

    fn write(&self, change: impl FnOnce(&mut AppWrite<'_>) -> Result<(), TableErr>) {
        self.0.write(change).unwrap();
    }

    fn read(&self) -> AppRead {
        self.0.read().unwrap()
    }
}

impl Store for Holobase {
    type Tatp = tatp::Tatp;
    type Ycsb = ycsb::Ycsb;
    type Players = players::Players;

    fn create(dir: &Path, _: Setup) -> Self {
        Self(Arc::new(App::create_new(dir.join(Self::FILE)).unwrap()))
    }

    fn open(dir: &Path, _: Setup) -> Self {
        Self(Arc::new(App::open_existing(dir.join(Self::FILE)).unwrap()))
    }

    fn add_index(dir: &Path, team: u64) -> u64 {
        let app = indexed::App::reconcile(dir.join(Self::FILE)).unwrap();
        let users = &app.read().unwrap().plain_users;

        users
            .team()
            .get_keys(&team)
            .unwrap()
            .map(Result::unwrap)
            .count() as u64
    }

    fn connect(&self, _: usize) -> Self {
        Self(Arc::clone(&self.0))
    }

    fn finish_loading(&self) {}

    fn settle(&self) {}

    fn insert_users(&self, users: &[(u64, User)]) {
        self.write(|tx| {
            users
                .iter()
                .try_for_each(|(id, user)| tx.users.insert(id, user))
        });
    }

    fn insert_plain_users(&self, users: &[(u64, User)]) {
        self.write(|tx| {
            users
                .iter()
                .try_for_each(|(id, user)| tx.plain_users.insert(id, user))
        });
    }

    fn insert_messages(&self, messages: &[((u64, u64), Message)]) {
        self.write(|tx| {
            messages
                .iter()
                .try_for_each(|(key, message)| tx.messages.insert(key, message))
        });
    }

    fn insert_objects(&self, objects: &[(Hash, Object)]) {
        self.write(|tx| {
            objects
                .iter()
                .try_for_each(|(hash, object)| tx.objects.insert(hash, object))
        });
    }

    fn set_teams(&self, teams: &[(u64, u64)]) {
        self.write(|tx| {
            for (id, team) in teams {
                let mut user = tx.users.get(id)?.unwrap().to_owned();
                user.team = *team;
                assert!(tx.users.replace(id, &user)?);
            }

            Ok(())
        });
    }

    fn remove_users(&self, ids: &[u64]) {
        self.write(|tx| {
            ids.iter()
                .try_for_each(|id| tx.users.remove(id).map(|had| assert!(had)))
        });
    }

    fn users(&self, ids: &[u64]) -> u64 {
        let users = &self.read().users;
        let user = |id| users.get(id).unwrap().unwrap().to_owned();

        ids.iter().map(|id| user(id).sum()).sum()
    }

    fn scores(&self, ids: &[u64]) -> u64 {
        let users = &self.read().users;
        let score = |id| users.get(id).unwrap().unwrap().view().score();

        ids.iter().map(score).sum()
    }

    fn users_apart(&self, ids: &[u64]) -> u64 {
        let user = |id| self.read().users.get(id).unwrap().unwrap().to_owned();

        ids.iter().map(|id| user(id).sum()).sum()
    }

    fn users_by_email(&self, emails: &[&str]) -> u64 {
        let users = &self.read().users;
        let user = |email| users.email().get_owned(email).unwrap().unwrap().1;

        emails.iter().map(|email| user(email).sum()).sum()
    }

    fn team_scores(&self, teams: &[u64]) -> u64 {
        let users = &self.read().users;

        teams
            .iter()
            .flat_map(|team| users.team().get(team).unwrap())
            .map(|user| user.unwrap().1.view().score())
            .sum()
    }

    fn newest_users(&self, times: usize) -> u64 {
        let users = &self.read().users;
        let newest = || users.created().range(..).unwrap().rev().take(20);

        (0..times)
            .flat_map(|_| newest())
            .map(|user| user.unwrap().1.to_owned().sum())
            .sum()
    }

    fn newest_messages(&self, channels: &[u64]) -> u64 {
        let messages = &self.read().messages;
        let newest = |channel| {
            let numbers = (channel, 0)..=(channel, u64::MAX);
            messages.range(numbers).unwrap().rev().take(50)
        };

        channels
            .iter()
            .flat_map(|channel| newest(*channel))
            .map(|message| {
                let (key, message) = message.unwrap();
                let message = black_box(message.to_owned());
                key.to_owned().1 + message.author + message.text.len() as u64
            })
            .sum()
    }

    fn user_count(&self) -> u64 {
        self.read().users.len().unwrap()
    }

    fn score_sum(&self) -> u64 {
        let users = &self.read().users;
        let all = users.range(..).unwrap();

        all.map(|user| user.unwrap().1.view().score()).sum()
    }

    fn scan_users(&self) -> u64 {
        let users = &self.read().users;
        let all = users.range(..).unwrap();

        all.map(|user| {
            let user = user.unwrap().1;
            let user = black_box(user.view());
            let text = user.email().len() + user.name().len() + user.note().len();
            user.team() + user.created() + user.score() + text as u64
        })
        .sum()
    }

    fn scan_objects(&self, mut visit: impl FnMut(Hash, u64, u64)) {
        let objects = &self.read().objects;
        for row in objects.range(..).unwrap() {
            let (hash, object) = row.unwrap();
            let object = object.view();
            visit(hash.to_owned(), object.size(), object.kind());
        }
    }

    fn hash_users(&self) -> u64 {
        let users = &self.read().users;
        let mut hasher = DefaultHasher::new();
        for row in users.range(..).unwrap() {
            let (id, user) = row.unwrap();
            (id.to_owned(), user.to_owned()).hash(&mut hasher);
        }
        let mut hash_index = |id: u64, user: User| (id, user).hash(&mut hasher);
        for row in users.email().range(..).unwrap() {
            let (id, user) = row.unwrap();
            hash_index(id.to_owned(), user.to_owned());
        }
        for row in users.team().range(..).unwrap() {
            let (id, user) = row.unwrap();
            hash_index(id.to_owned(), user.to_owned());
        }
        for row in users.created().range(..).unwrap() {
            let (id, user) = row.unwrap();
            hash_index(id.to_owned(), user.to_owned());
        }

        hasher.finish()
    }
}
