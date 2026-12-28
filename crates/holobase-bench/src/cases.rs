//! Holobase Bench - Cases
//! =======================
//!
//! Every case is written once and runs on all databases. In all of them a lower
//! number is better.

#[cfg(any(windows, target_os = "linux"))]
use crate::system::System;
use crate::{
    data::*,
    players::Step,
    report::Unit,
    store::*,
    tatp::{Kind, Transaction},
    ycsb::Mix,
};
use std::{
    cell::OnceCell,
    fs,
    path::{Path, PathBuf},
    process::Command,
    slice,
    sync::{Arc, mpsc},
    thread,
    time::{Duration, Instant},
};

pub struct Case<S: Store> {
    pub name: &'static str,
    pub unit: Unit,
    pub rounds: usize,
    pub setups: &'static [Setup],
    pub run: fn(&Bench<'_, S>, usize) -> Sample,
}

/// What one round of a case gave.
pub struct Sample {
    /// For one operation.
    pub value: f64,
    /// All databases must have the same.
    pub answer: u64,
}

impl Sample {
    fn new(time: Duration, operations: usize, answer: u64) -> Self {
        Self {
            value: time.as_nanos() as f64 / operations as f64,
            answer,
        }
    }
}

/// A database of either kind.
pub trait Contestant {
    /// Runs one round of the case with this number.
    fn run(&self, case: usize, round: usize) -> Sample;
}

/// One database and the files it works on.
pub struct Bench<'data, S: Store> {
    store: S,
    setup: Setup,
    data: &'data Data,
    dir: PathBuf,
    /// A closed database with everything that the cases read.
    loaded: PathBuf,
    // The published workloads have files of their own, which are loaded when a case needs
    // them.
    tatp: OnceCell<S::Tatp>,
    ycsb: OnceCell<S::Ycsb>,
    players: OnceCell<S::Players>,
}

impl<S: Store + 'static> Case<S> {
    const USUAL: &'static [Setup] = &[
        Setup::RedbBincode,
        Setup::RedbRkyv,
        Setup::Holobase,
        Setup::Sqlite,
    ];
    const COMMITS: &'static [Setup] = &[
        Setup::RedbBincode,
        Setup::RedbRkyv,
        Setup::Holobase,
        Setup::Sqlite,
        Setup::SqliteRelaxed,
    ];
    const FILES: &'static [Setup] = &[
        Setup::RedbBincode,
        Setup::RedbRkyv,
        Setup::Holobase,
        Setup::Sqlite,
        Setup::SqliteMapped,
    ];
    const LOADS: &'static [Setup] = &[
        Setup::RedbBincode,
        Setup::RedbRkyv,
        Setup::Holobase,
        Setup::Sqlite,
        Setup::SqliteJournal,
    ];
    const ALONE: &'static [Setup] = &[
        Setup::RedbBincode,
        Setup::RedbRkyv,
        Setup::Holobase,
        Setup::Sqlite,
        Setup::SqliteExclusive,
    ];
    const MIXES: &'static [Setup] = &[
        Setup::Holobase,
        Setup::Sqlite,
        Setup::SqliteRelaxed,
        Setup::SqliteExclusive,
    ];
    /// How many users one round inserts when each has a commit of its own.
    const SINGLE: usize = 300;

    const fn new(name: &'static str, run: fn(&Bench<'_, S>, usize) -> Sample) -> Self {
        Self {
            name,
            unit: Unit::Nanoseconds,
            rounds: 15,
            setups: Self::USUAL,
            run,
        }
    }

    const fn with(self, setups: &'static [Setup]) -> Self {
        Self { setups, ..self }
    }

    /// For cases that take long.
    const fn rounds(self, rounds: usize) -> Self {
        Self { rounds, ..self }
    }

    /// For numbers that are the same in every round.
    const fn bytes(self) -> Self {
        Self {
            unit: Unit::Bytes,
            rounds: 1,
            ..self
        }
    }

    pub const ALL: &'static [Self] = if cfg!(feature = "published") {
        Self::PUBLISHED
    } else {
        Self::OWN
    };

    const OWN: &'static [Self] = &[
        // Reading, on tables as they are after loading.
        Self::new("get: whole record by id", |bench, round| {
            let ids = bench.data.ids(round, 20_000);
            bench.read(ids.len(), |store| store.users(ids))
        }),
        Self::new("get: one field by id", |bench, round| {
            let ids = bench.data.ids(round, 20_000);
            bench.read(ids.len(), |store| store.scores(ids))
        }),
        Self::new("get: whole record, a transaction each", |bench, round| {
            let ids = bench.data.ids(round, 10_000);
            bench.read(ids.len(), |store| store.users_apart(ids))
        })
        .with(Self::ALONE),
        Self::new("get: whole record by unique index", |bench, round| {
            let ids = bench.data.ids(round, 20_000).iter();
            let emails =
                Vec::from_iter(ids.map(|id| bench.data.users[*id as usize].1.email.as_str()));
            bench.read(emails.len(), |store| store.users_by_email(&emails))
        }),
        Self::new("list: scores of a team of 100", |bench, round| {
            let first = Data::LARGE_TEAM + 1 + round as u64 * 7;
            let teams = Vec::from_iter(first..first + 50).repeat(5);
            bench.read(teams.len(), |store| store.team_scores(&teams))
        }),
        Self::new("list: newest 20 by index", |bench, _| {
            bench.read(2000, |store| store.newest_users(2000))
        }),
        Self::new("list: newest 50 of a channel", |bench, _| {
            let channels = Vec::from_iter(Data::CHANNELS).repeat(10);
            bench.read(channels.len(), |store| store.newest_messages(&channels))
        }),
        Self::new("scan: every field, per user", |bench, _| {
            bench.read(bench.data.users.len(), |store| store.scan_users())
        }),
        Self::new("scan: sum of one field, per user", |bench, _| {
            bench.read(bench.data.users.len(), |store| store.score_sum())
        }),
        Self::new(
            "threads: get by id, 4 threads beside a writer",
            |bench, round| bench.beside_writer(round),
        )
        .with(Self::FILES)
        .rounds(7),
        // Writing. Every case undoes its changes.
        Self::new(
            "insert: commit of 1 record with 3 indexes",
            |bench, round| {
                let users = &bench.data.new_users[..Self::SINGLE];
                bench.write(
                    round,
                    users.len(),
                    |store| {
                        users
                            .iter()
                            .for_each(|user| store.insert_users(slice::from_ref(user)))
                    },
                    S::hash_users,
                    |store| store.remove_users(&Bench::<S>::ids(users)),
                )
            },
        )
        .with(Self::COMMITS),
        #[cfg(any(windows, target_os = "linux"))]
        Self::new("insert: bytes written by such a commit", |bench, _| {
            let users = &bench.data.new_users[..Self::SINGLE];
            let before = System::bytes_written();
            users
                .iter()
                .for_each(|user| bench.store.insert_users(slice::from_ref(user)));
            bench.store.settle();
            let written = System::bytes_written() - before;
            bench.store.remove_users(&Bench::<S>::ids(users));
            bench.store.settle();
            Sample {
                value: written as f64 / users.len() as f64,
                answer: 0,
            }
        })
        .bytes(),
        Self::new("load: record with 3 indexes", |bench, _| {
            bench.load(
                bench.data.users.len(),
                |store| store.insert_users(&bench.data.users),
                |store| {
                    assert_eq!(store.user_count(), bench.data.rows, "incomplete user load");
                    store.hash_users()
                },
            )
        })
        .with(Self::LOADS)
        .rounds(7),
        Self::new(
            "load: small record with a random 32-byte key",
            |bench, _| {
                let objects = &bench.data.objects;
                bench.load(
                    objects.len(),
                    |store| store.insert_objects(objects),
                    |store| {
                        let mut expected = Vec::from_iter(objects);
                        expected.sort_unstable_by_key(|(key, _)| *key);
                        let mut expected = expected.into_iter();
                        let mut count = 0;
                        store.scan_objects(|hash, size, kind| {
                            let (key, object) = expected.next().expect("unexpected object");
                            assert_eq!((hash, size, kind), (*key, object.size, object.kind));
                            count += 1;
                        });
                        assert_eq!(count, objects.len() as u64, "incomplete object load");
                        count
                    },
                )
            },
        )
        .with(Self::LOADS)
        .rounds(7),
        Self::new(
            "change: one indexed field, 1000 per commit",
            |bench, round| {
                let teams = |more| {
                    let users = bench.data.some_users.iter();
                    Vec::from_iter(users.map(|(id, user)| (*id, user.team + more)))
                };
                let (old, new) = (teams(0), teams(1));
                bench.write(
                    round,
                    new.len(),
                    |store| store.set_teams(&new),
                    S::hash_users,
                    |store| store.set_teams(&old),
                )
            },
        ),
        Self::new(
            "remove: record with 3 indexes, 1000 per commit",
            |bench, round| {
                let users = &bench.data.some_users;
                let ids = Bench::<S>::ids(users);
                bench.write(
                    round,
                    users.len(),
                    |store| store.remove_users(&ids),
                    S::hash_users,
                    |store| store.insert_users(users),
                )
            },
        ),
        // The life of a file.
        Self::new("file: open, get one record, close", |bench, round| {
            let dir = bench.folder("opened");
            if round == 0 {
                bench.copy(&bench.loaded, &dir);
            }
            let start = Instant::now();
            let answer = S::open(&dir, bench.setup).users(&[1]);
            Sample::new(start.elapsed(), 1, answer)
        }),
        Self::new(
            "file: open after a crash, get one record",
            |bench, round| {
                let (crashed, dir) = (bench.folder("crashed"), bench.folder("recovered"));
                if round == 0 {
                    bench.copy(&bench.loaded, &crashed);
                    bench.crash(&crashed);
                }
                bench.copy(&crashed, &dir);
                let start = Instant::now();
                let store = S::open(&dir, bench.setup);
                let answer = store.users(&[1]);
                let sample = Sample::new(start.elapsed(), 1, answer);
                assert_eq!(
                    store.user_count(),
                    bench.data.rows + Bench::<S>::BEFORE_CRASH as u64
                );
                sample
            },
        )
        .rounds(7),
        Self::new("file: open and add an index, per record", |bench, round| {
            let (plain, dir) = (bench.folder("plain"), bench.folder("indexed"));
            if round == 0 {
                fs::create_dir(&plain).unwrap();
                let store = S::create(&plain, bench.setup);
                store.insert_plain_users(&bench.data.users);
                store.finish_loading();
            }
            bench.copy(&plain, &dir);
            let start = Instant::now();
            let answer = S::add_index(&dir, Data::LARGE_TEAM);
            Sample::new(start.elapsed(), bench.data.users.len(), answer)
        })
        .rounds(7),
        Self::new(
            "file: size per record after replacing half of them",
            |bench, _| bench.size(),
        )
        .bytes(),
    ];

    /// The writing ones make about as many changes per round as SQLite collects in its log
    /// before it copies them into the file.
    const PUBLISHED: &'static [Self] = &[
        Self::new("TATP: standard mix of transactions", |bench, round| {
            bench.tatp(round, Transaction::MIX, 6000)
        })
        .with(Self::MIXES)
        .rounds(7),
        Self::new(
            "TATP: get subscriber data, 35% of the mix",
            |bench, round| bench.tatp(round, &[Transaction::GET_SUBSCRIBER_DATA], 10_000),
        )
        .with(Self::ALONE),
        Self::new("TATP: get new destination, 10%", |bench, round| {
            bench.tatp(round, &[Transaction::GET_NEW_DESTINATION], 10_000)
        })
        .with(Self::ALONE),
        Self::new("TATP: get access data, 35%", |bench, round| {
            bench.tatp(round, &[Transaction::GET_ACCESS_DATA], 10_000)
        })
        .with(Self::ALONE),
        Self::new("TATP: update subscriber data, 2%", |bench, round| {
            bench.tatp(round, &[Transaction::UPDATE_SUBSCRIBER_DATA], 1000)
        })
        .with(Self::COMMITS)
        .rounds(7),
        Self::new("TATP: update location, 14%", |bench, round| {
            bench.tatp(round, &[Transaction::UPDATE_LOCATION], 1000)
        })
        .with(Self::COMMITS)
        .rounds(7),
        // One alone would run out of rows to add or to remove.
        Self::new(
            "TATP: insert or delete call forwarding, 4%",
            |bench, round| {
                let kinds = [
                    Transaction::INSERT_CALL_FORWARDING,
                    Transaction::DELETE_CALL_FORWARDING,
                ];
                bench.tatp(round, &kinds, 3000)
            },
        )
        .with(Self::COMMITS)
        .rounds(7),
        Self::new("YCSB A: 50% reads, 50% updates", |bench, round| {
            bench.ycsb(round, &Mix::A, 2000)
        })
        .with(Self::MIXES)
        .rounds(7),
        Self::new("YCSB B: 95% reads, 5% updates", |bench, round| {
            bench.ycsb(round, &Mix::B, 20_000)
        })
        .with(Self::MIXES)
        .rounds(7),
        Self::new("YCSB C: only reads", |bench, round| {
            bench.ycsb(round, &Mix::C, 10_000)
        })
        .with(Self::ALONE),
        Self::new(
            "YCSB D: 95% reads of new records, 5% inserts",
            |bench, round| bench.ycsb(round, &Mix::D, 20_000),
        )
        .with(Self::MIXES)
        .rounds(7),
        Self::new("YCSB E: 95% short scans, 5% inserts", |bench, round| {
            bench.ycsb(round, &Mix::E, 2000)
        })
        .with(Self::MIXES),
        Self::new(
            "YCSB F: 50% reads, 50% read-modify-writes",
            |bench, round| bench.ycsb(round, &Mix::F, 2000),
        )
        .with(Self::MIXES)
        .rounds(7),
        Self::new("player: get whole", |bench, round| {
            bench.players(round, Step::read(bench.data, round, 2000))
        }),
        Self::new("player: get one field", |bench, round| {
            bench.players(round, Step::read_game_type(bench.data, round, 20_000))
        }),
        Self::new("player: insert, 1000 per commit", |bench, round| {
            bench.players(round, Step::insert(bench.data, round, 1000))
        }),
        Self::new(
            "player: change 4 fields, 1000 per commit",
            |bench, round| bench.players(round, Step::respawn(bench.data, round, 1000)),
        ),
    ];
}

impl<S: Store + 'static> Contestant for Bench<'_, S> {
    fn run(&self, case: usize, round: usize) -> Sample {
        (Case::<S>::ALL[case].run)(self, round)
    }
}

impl<'data, S: Store + 'static> Bench<'data, S> {
    /// How many commits are made before a crash.
    const BEFORE_CRASH: usize = 100;

    pub fn new(root: &Path, setup: Setup, data: &'data Data) -> Self {
        // All set-ups of SQLite have the same file.
        let loaded = root.join(match setup {
            Setup::RedbBincode => "loaded-redb-bincode",
            Setup::RedbRkyv => "loaded-redb-rkyv",
            Setup::Holobase => "loaded-holobase",
            _ => "loaded-sqlite",
        });
        if !loaded.exists() {
            fs::create_dir(&loaded).unwrap();
            let store = S::create(&loaded, setup);
            store.insert_users(&data.users);
            store.insert_messages(&data.messages);
            store.finish_loading();
        }
        let dir = root.join(setup.name());
        fs::create_dir(&dir).unwrap();
        let main = dir.join("main");
        Self::copy_files(&loaded, &main);

        Self {
            store: S::open(&main, setup),
            setup,
            data,
            dir,
            loaded,
            tatp: OnceCell::new(),
            ycsb: OnceCell::new(),
            players: OnceCell::new(),
        }
    }

    fn ids(users: &[(u64, User)]) -> Vec<u64> {
        users.iter().map(|(id, _)| *id).collect()
    }

    fn folder(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    fn copy(&self, from: &Path, to: &Path) {
        let _ = fs::remove_dir_all(to);
        Self::copy_files(from, to);
    }

    fn copy_files(from: &Path, to: &Path) {
        fs::create_dir(to).unwrap();
        for file in fs::read_dir(from).unwrap() {
            let file = file.unwrap();
            let copy = to.join(file.file_name());
            fs::copy(file.path(), &copy).unwrap();
            // A virus scanner looks at it now and not while the clock runs.
            fs::read(copy).unwrap();
        }
    }

    fn read(&self, operations: usize, read: impl FnOnce(&S) -> u64) -> Sample {
        let start = Instant::now();
        let answer = read(&self.store);

        Sample::new(start.elapsed(), operations, answer)
    }

    fn write(
        &self,
        round: usize,
        operations: usize,
        change: impl FnOnce(&S),
        hash: impl FnOnce(&S) -> u64,
        undo: impl FnOnce(&S),
    ) -> Sample {
        let start = Instant::now();
        change(&self.store);
        self.store.settle();
        let time = start.elapsed();
        // This takes longer than the write, so only the round that does not count has it.
        let answer = if round == 0 { hash(&self.store) } else { 0 };
        undo(&self.store);
        self.store.settle();

        Sample::new(time, operations, answer)
    }

    fn tatp(&self, round: usize, kinds: &[Kind], operations: usize) -> Sample {
        let work = Transaction::work(self.data, round, kinds, operations);

        self.work("tatp", &self.tatp, round, work)
    }

    fn ycsb(&self, round: usize, mix: &Mix, operations: usize) -> Sample {
        let work = mix.work(self.data, round, operations);

        self.work("ycsb", &self.ycsb, round, work)
    }

    fn players(&self, round: usize, work: Work<Step>) -> Sample {
        self.work("players", &self.players, round, work)
    }

    /// Runs a round of a published workload.
    fn work<Step, D: Runs<Step>>(
        &self,
        name: &str,
        store: &OnceCell<D>,
        round: usize,
        work: Work<Step>,
    ) -> Sample {
        let store = store.get_or_init(|| {
            let dir = self.folder(name);
            fs::create_dir(&dir).unwrap();
            D::load(&dir, self.setup, self.data)
        });
        let start = Instant::now();
        let mut answer = store.run(&work.steps);
        if work.undo.is_some() {
            store.settle();
        }
        let time = start.elapsed();
        if let Some(undo) = work.undo {
            if round == 0 {
                answer += store.hash() >> 1;
            }
            store.run(&undo);
            store.settle();
        }

        Sample::new(time, work.operations, answer)
    }

    /// Writes into a new file.
    fn load(
        &self,
        operations: usize,
        load: impl FnOnce(&S),
        check: impl FnOnce(&S) -> u64,
    ) -> Sample {
        let dir = self.folder("load");
        fs::create_dir(&dir).unwrap();
        let store = S::create(&dir, self.setup);
        let start = Instant::now();
        load(&store);
        store.settle();
        let time = start.elapsed();
        let sample = Sample::new(time, operations, check(&store));
        drop(store);
        fs::remove_dir_all(dir).unwrap();

        sample
    }

    /// Gets records in 4 threads while another one commits.
    fn beside_writer(&self, round: usize) -> Sample {
        const THREADS: usize = 4;

        let users = &self.data.new_users[..Case::<S>::SINGLE];
        let data = self.data;
        let sample = thread::scope(|scope| {
            let writer = self.store.connect(THREADS + 1);
            // Dropping the writer's only strong reference also stops readers on panic.
            let writing = Arc::new(());
            let (ready, waiting) = mpsc::channel();
            let threads: [_; THREADS] = core::array::from_fn(|thread| {
                let store = self.store.connect(THREADS + 1);
                let writing = Arc::downgrade(&writing);
                let ready = ready.clone();
                scope.spawn(move || {
                    let mut ids = data.ids(round + thread, 20_000).to_vec();
                    Rng::new(thread as u64, round).shuffle(&mut ids);
                    let sum = |ids: &[u64]| {
                        ids.iter()
                            .map(|id| data.users[*id as usize].1.sum())
                            .sum::<u64>()
                    };
                    let full = sum(&ids);
                    assert_eq!(store.users(&ids), full, "wrong reader warmup");
                    let (start, wait) = mpsc::channel();
                    if ready.send(start).is_err() {
                        return 0;
                    }
                    drop(ready);
                    if wait.recv().is_err() {
                        return 0;
                    }
                    let mut gets = 0;
                    let mut concurrent = 0;
                    let mut answer = 0;
                    // A new transaction after 100 gets sees what was written.
                    for ids in ids.chunks(100).cycle() {
                        answer += store.users(ids);
                        gets += ids.len();
                        // Check every batch, but count only those finished before the stop.
                        if writing.strong_count() == 0 {
                            break;
                        }
                        concurrent = gets;
                    }
                    let expected = full * (gets / ids.len()) as u64 + sum(&ids[..gets % ids.len()]);
                    assert_eq!(answer, expected, "wrong concurrent read");
                    concurrent
                })
            });
            drop(ready);
            let readers = Vec::from_iter(waiting);
            assert_eq!(readers.len(), THREADS, "reader failed during warmup");
            let start = Instant::now();
            for reader in readers {
                reader.send(()).unwrap();
            }
            users
                .iter()
                .for_each(|user| writer.insert_users(slice::from_ref(user)));
            drop(writing);
            let time = start.elapsed();
            let gets = threads.map(|thread| thread.join().unwrap());
            assert!(!gets.contains(&0), "a reader completed no concurrent reads");

            Sample::new(time, gets.iter().sum(), 0)
        });
        self.store.remove_users(&Self::ids(users));
        self.store.settle();

        sample
    }

    /// Lets another process write to a database and end without closing it.
    fn crash(&self, dir: &Path) {
        let program = std::env::current_exe().unwrap();
        let rows = self.data.rows.to_string();
        let mut child = Command::new(program);
        child
            .arg("--crash")
            .arg(self.setup.name())
            .arg(dir)
            .arg(rows);
        assert!(child.status().unwrap().success());
    }

    /// The other process.
    pub fn write_and_crash(dir: &Path, setup: Setup, data: &Data) -> ! {
        let store = S::open(dir, setup);
        for user in &data.new_users[..Self::BEFORE_CRASH] {
            store.insert_users(slice::from_ref(user));
        }
        // Does not drop the database.
        std::process::exit(0)
    }

    /// Returns the bytes per record of a closed file. More changes than these do not let it
    /// grow any further.
    fn size(&self) -> Sample {
        let dir = self.folder("size");
        fs::create_dir(&dir).unwrap();
        let store = S::create(&dir, self.setup);
        store.insert_users(&self.data.users);
        let new = &self.data.new_users;
        let old = &self.data.shuffled[..new.len()];
        for (old, new) in old.chunks(1000).zip(new.chunks(1000)) {
            store.remove_users(old);
            store.insert_users(new);
        }
        let answer = store.user_count();
        assert_eq!(answer, self.data.rows, "replacements changed the row count");
        drop(store);
        let files = fs::read_dir(&dir).unwrap();
        let size: u64 = files
            .map(|file| file.unwrap().metadata().unwrap().len())
            .sum();
        fs::remove_dir_all(dir).unwrap();

        Sample {
            value: size as f64 / answer as f64,
            answer,
        }
    }
}
