//! Holobase Bench - Data
//! ======================
//!
//! The records that all databases store. They are the same in every run.

use holobase::holobase;
use serde::{Deserialize, Serialize};
use std::{hint::black_box, ops::Range};

#[holobase]
#[derive(Clone, Hash, Serialize, Deserialize)]
pub struct User {
    pub email: String,
    pub team: u64,
    pub created: u64,
    pub name: String,
    pub score: u64,
    pub note: String,
}

impl User {
    /// Touches every field, so that no database can skip one.
    pub fn sum(&self) -> u64 {
        let user = black_box(self);
        let text = user.email.len() + user.name.len() + user.note.len();

        user.team + user.created + user.score + text as u64
    }
}

#[holobase]
#[derive(Serialize, Deserialize)]
pub struct Message {
    pub author: u64,
    pub text: String,
}

#[holobase]
#[derive(Serialize, Deserialize)]
pub struct Object {
    pub size: u64,
    pub kind: u64,
}

pub type Hash = [u8; 32];

pub struct Data {
    pub rows: u64,
    /// In the order of their ids, which start at 0.
    pub users: Vec<(u64, User)>,
    /// Users with the ids after those.
    pub new_users: Vec<(u64, User)>,
    /// A few of `users` in random order.
    pub some_users: Vec<(u64, User)>,
    /// All ids of `users` in random order.
    pub shuffled: Vec<u64>,
    /// In the order they were sent, by channel and number.
    pub messages: Vec<((u64, u64), Message)>,
    pub objects: Vec<(Hash, Object)>,
}

impl Data {
    /// Goes up when the data, a case or what holobase promises changes, because times from
    /// before cannot be compared then. A new case does not count if it is the last one and
    /// needs no other data, and a comparison leaves it out.
    pub const VERSION: u32 = 4;
    pub const CHANNELS: Range<u64> = 1000..1200;
    /// A tenth of the users are in it. The teams after it have about 100.
    pub const LARGE_TEAM: u64 = 1000;
    pub const MIN_ROWS: u64 = 20_000;

    pub fn new(rows: u64) -> Self {
        let rng = &mut Rng(1);
        let mut users = Self::users(0..rows + rows / 2, rows, rng);
        let new_users = users.split_off(rows as usize);
        let mut shuffled = Vec::from_iter(0..rows);
        rng.shuffle(&mut shuffled);
        let some_users = shuffled[..1000]
            .iter()
            .map(|id| users[*id as usize].clone());

        Self {
            rows,
            some_users: some_users.collect(),
            users,
            new_users,
            shuffled,
            messages: (0..rows)
                .map(|at| {
                    let message = Message {
                        author: rng.below(rows),
                        text: rng.text(20, 120),
                    };
                    let channels = Self::CHANNELS.end - Self::CHANNELS.start;
                    (
                        (Self::CHANNELS.start + at % channels, at / channels),
                        message,
                    )
                })
                .collect(),
            objects: (0..rows)
                .map(|_| {
                    let object = Object {
                        size: rng.below(1 << 30),
                        kind: rng.below(8),
                    };
                    (rng.hash(), object)
                })
                .collect(),
        }
    }

    fn users(ids: Range<u64>, rows: u64, rng: &mut Rng) -> Vec<(u64, User)> {
        ids.map(|id| {
            let user = User {
                // Each id gives another number, in random order.
                email: format!("{:016x}@example.com", Self::scramble(id)),
                team: match rng.below(10) {
                    0 => Self::LARGE_TEAM,
                    _ => Self::LARGE_TEAM + 1 + rng.below(rows * 9 / 10 / 100),
                },
                created: 1_700_000_000 + id / 3,
                name: rng.text(8, 24),
                score: rng.below(1000),
                note: rng.text(60, 140),
            };
            (id, user)
        })
        .collect()
    }

    pub fn scramble(number: u64) -> u64 {
        // Odd, so no two numbers become the same.
        number.wrapping_add(1).wrapping_mul(0x9E37_79B9_7F4A_7C15)
    }

    /// Ids in random order, and other ones in each round if there are enough.
    pub fn ids(&self, round: usize, count: usize) -> &[u64] {
        let starts = self.shuffled.len() - count + 1;

        &self.shuffled[round * count % starts..][..count]
    }
}

pub struct Rng(u64);

impl Rng {
    /// Gives other numbers for each case and round. If two cases wrote the same values,
    /// the second one would be too fast: SQLite does not write a page that stays the same.
    pub fn new(case: u64, round: usize) -> Self {
        Self(Data::scramble(case << 32 | round as u64))
    }

    pub fn bits(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;

        self.0
    }

    pub fn below(&mut self, limit: u64) -> u64 {
        // From the high bits, because the low ones depend on those of the last number.
        ((u128::from(self.bits()) * u128::from(limit)) >> 64) as u64
    }

    pub fn shuffle(&mut self, ids: &mut [u64]) {
        for at in (1..ids.len()).rev() {
            ids.swap(at, self.below(at as u64 + 1) as usize);
        }
    }

    /// From 0 to under 1.
    pub fn fraction(&mut self) -> f64 {
        (self.bits() >> 11) as f64 / (1_u64 << 53) as f64
    }

    pub fn flip(&mut self) -> bool {
        self.below(2) == 0
    }

    pub fn text(&mut self, min: u64, max: u64) -> String {
        let len = min + self.below(max - min);

        (0..len)
            .map(|_| char::from(b"abcdefghijklmnopqrstuvwxyz    "[self.below(30) as usize]))
            .collect()
    }

    fn hash(&mut self) -> Hash {
        core::array::from_fn(|_| self.below(256) as u8)
    }
}
