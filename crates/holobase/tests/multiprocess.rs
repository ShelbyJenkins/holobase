//! Shared database contracts across independent processes.

#![cfg(any(windows, target_os = "linux", target_os = "macos"))]

use holobase::{
    database, holobase,
    logical::{DatabaseErr, SharedOpenErr, TableErr},
    record_table,
};
use std::{
    env, fs,
    io::{self, BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::{self, Child, ChildStdout, Command, Stdio},
    sync::Barrier,
    thread,
    time::Duration,
};

#[holobase]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Count {
    value: u64,
    group: u64,
}

impl Count {
    fn new(value: u64) -> Self {
        Self {
            value,
            group: value % 7,
        }
    }
}

record_table!(u64, Count, pub Counters, 1, indexes(unique value, many group));
record_table!(u64, Count, pub Entries, 1);
database! {
    pub App<1> {
        counters: Counters<1>,
        entries: Entries<1>,
    }
}

database! {
    pub Other<1> {
        entries: Entries<1>,
    }
}

/// The database before `entries` was added to it.
mod older {
    use super::*;

    database! {
        pub App<1> {
            counters: Counters<1>,
        }
    }
}

impl App {
    const WRITES: u64 = 80;

    fn shared(path: &Path) -> Self {
        Self::builder().open_shared_existing(path).unwrap()
    }

    fn increment(&self) {
        let replaced = self
            .write(|tx| {
                let previous = tx.counters.get(&0)?.unwrap().to_owned().value;
                tx.counters.replace(&0, &Count::new(previous + 1))
            })
            .unwrap();
        assert!(replaced);
    }

    fn claim_unique_value(&self, key: u64) -> bool {
        match self.write(|tx| tx.counters.insert(&key, &Count::new(999))) {
            Ok(()) => true,
            Err(TableErr::ValueExists { .. }) => false,
            Err(error) => panic!("{error}"),
        }
    }
}

impl AppRead {
    fn check_counter(&self, value: u64) {
        let counter = Count::new(value);
        assert_eq!(self.counters.get(&0).unwrap().unwrap().to_owned(), counter);
        let group = self.counters.group().get_owned(&counter.group).unwrap();
        assert!(
            group.contains(&(0, counter)),
            "missing counter in {group:?}"
        );
        assert_eq!(
            self.counters.value().get_owned(&value).unwrap(),
            Some((0, counter))
        );
    }
}

#[test]
fn opening_and_closing_never_needs_recovery() {
    let file = Fixture::new();
    let start = Barrier::new(3);
    thread::scope(|scope| {
        for _ in 0..2 {
            scope.spawn(|| {
                start.wait();
                for _ in 0..100 {
                    drop(App::shared(&file.path));
                }
            });
        }
        start.wait();
        for _ in 0..200 {
            App::read_existing(&file.path).unwrap().check_counter(0);
        }
    });
    App::check_integrity(&file.path).unwrap();
}

#[test]
fn open_waits_for_writer_handoff() {
    use std::{
        cell::Cell,
        sync::mpsc::{self, RecvTimeoutError},
    };

    let file = Fixture::new();
    let previous = App::shared(&file.path);
    previous.increment();

    thread::scope(|scope| {
        let timeout = Duration::from_secs(10);
        let (opening, waiting) = mpsc::channel();
        let (resume, paused) = mpsc::channel();
        let path = &file.path;
        // redb holds the writer lock during the repair callback, before the new writer is ready.
        let next = scope.spawn(move || {
            let first = Cell::new(true);
            let mut builder = redb::Database::builder();
            builder
                .set_concurrency_mode(redb::ConcurrencyMode::MultiWriter)
                .set_check_integrity_on_open(true)
                .set_repair_callback(move |_| {
                    if first.replace(false) {
                        opening.send(()).unwrap();
                        paused.recv_timeout(timeout).unwrap();
                    }
                });
            builder.open(path).unwrap()
        });
        waiting
            .recv_timeout(timeout)
            .expect("writer did not reach the opening pause");
        drop(previous);

        let (started, ready) = mpsc::channel();
        let (done, result) = mpsc::channel();
        for write in [false, true] {
            let started = started.clone();
            let done = done.clone();
            scope.spawn(move || {
                started.send(()).unwrap();
                let opened = if write {
                    App::builder()
                        .open_shared_existing(path)
                        .map(|db| db.read().unwrap())
                } else {
                    App::read_existing(path)
                };
                if let Ok(snapshot) = &opened {
                    snapshot.check_counter(1);
                }
                done.send(opened.map(drop)).unwrap();
            });
        }
        drop((started, done));
        for _ in 0..2 {
            ready
                .recv_timeout(timeout)
                .expect("reader thread did not start");
        }
        let before_resume = result.recv_timeout(Duration::from_millis(125));
        resume.send(()).unwrap();
        let next = next.join().unwrap();
        let completed = match before_resume {
            Ok(opened) => {
                opened.unwrap();
                1
            }
            Err(RecvTimeoutError::Timeout) => 0,
            Err(error) => panic!("{error}"),
        };
        for _ in completed..2 {
            result.recv_timeout(timeout).unwrap().unwrap();
        }
        drop(next);
    });
    App::check_integrity(&file.path).unwrap();
}

#[test]
fn first_starts_create_one_database() {
    if let Some(path) = Peer::child_path() {
        Peer::pause("ready");
        let db = App::builder().open_shared_or_create(&path).unwrap();
        let id = u64::from(process::id());
        db.write(|tx| tx.entries.insert(&id, &Count::new(id)))
            .unwrap();
        return;
    }

    for _ in 0..5 {
        let file = Fixture::new();
        fs::remove_file(&file.path).unwrap();
        let mut peers: [_; 6] =
            std::array::from_fn(|_| Peer::spawn("first_starts_create_one_database", &file.path));
        for peer in &mut peers {
            peer.expect("ready");
        }
        for peer in &mut peers {
            peer.resume();
        }
        for mut peer in peers {
            assert!(peer.child.wait().unwrap().success());
        }
        let entries = App::read_existing(&file.path).unwrap().entries.len();
        assert_eq!(entries.unwrap(), 6);
        App::check_integrity(&file.path).unwrap();
    }
}

#[test]
fn only_one_application_can_create_a_file() {
    for _ in 0..20 {
        let file = Fixture::new();
        fs::remove_file(&file.path).unwrap();
        let start = Barrier::new(2);
        let (app, other) = thread::scope(|scope| {
            let app = scope.spawn(|| {
                start.wait();
                App::builder().open_shared_or_create(&file.path).map(drop)
            });
            let other = scope.spawn(|| {
                start.wait();
                Other::builder().open_shared_or_create(&file.path).map(drop)
            });
            (app.join().unwrap(), other.join().unwrap())
        });
        assert!(matches!(
            (&app, &other),
            (
                Ok(()),
                Err(SharedOpenErr::Database(DatabaseErr::FileIdentity { .. }))
            ) | (
                Err(SharedOpenErr::Database(DatabaseErr::FileIdentity { .. })),
                Ok(())
            )
        ));
        if app.is_ok() {
            App::check_integrity(&file.path).unwrap();
        } else {
            Other::check_integrity(&file.path).unwrap();
        }
    }
}

#[test]
fn a_table_is_added_while_an_older_version_is_open() {
    let file = Fixture::new();
    fs::remove_file(&file.path).unwrap();
    let older = older::App::builder()
        .open_shared_or_create(&file.path)
        .unwrap();
    let before = older.read().unwrap();
    assert!(matches!(
        App::builder().open_shared_existing(&file.path),
        Err(SharedOpenErr::TableMissing { table: "Entries:1" })
    ));

    let newer = App::builder().open_shared_or_create(&file.path).unwrap();
    newer
        .write(|tx| tx.entries.insert(&1, &Count::new(1)))
        .unwrap();
    older
        .write(|tx| tx.counters.insert(&0, &Count::new(0)))
        .unwrap();
    newer.read().unwrap().check_counter(0);
    assert_eq!(newer.read().unwrap().entries.len().unwrap(), 1);
    assert_eq!(before.counters.len().unwrap(), 0);
    drop((older, before, newer));

    // An exclusive owner is reported at once instead of being waited for.
    let owner = App::open_existing(&file.path).unwrap();
    assert!(matches!(
        App::builder().open_shared_or_create(&file.path),
        Err(SharedOpenErr::Database(DatabaseErr::AlreadyOpen))
    ));
    drop(owner);
    drop(older::App::open_existing(&file.path).unwrap());
    App::check_integrity(&file.path).unwrap();
}

#[test]
fn try_write_and_drop_during_an_active_write() {
    if let Some(path) = Peer::child_path() {
        let writer = App::shared(&path);
        let contender = App::shared(&path);
        let expect_busy = |handle: &App| {
            let result = handle.try_write::<(), TableErr>(|_| panic!("ran while busy"));
            assert_eq!(result.unwrap(), None);
        };
        writer
            .write(|_| {
                expect_busy(&writer);
                thread::scope(|scope| {
                    scope.spawn(|| expect_busy(&writer));
                });
                expect_busy(&contender);
                Ok::<_, TableErr>(())
            })
            .unwrap();

        Peer::pause("open");
        expect_busy(&contender);
        drop(writer);
        Peer::pause("busy");

        let replaced = contender
            .try_write(|tx| {
                let previous = tx.counters.get(&0)?.unwrap().to_owned().value;
                tx.counters.replace(&0, &Count::new(previous + 1))
            })
            .unwrap();
        assert_eq!(replaced, Some(true));
        return;
    }

    let file = Fixture::new();
    let db = App::shared(&file.path);
    let mut peer = Peer::spawn("try_write_and_drop_during_an_active_write", &file.path);
    peer.expect("open");
    db.write(|tx| {
        assert!(tx.counters.replace(&0, &Count::new(1))?);
        peer.resume();
        peer.expect("busy");
        Ok::<_, TableErr>(())
    })
    .unwrap();
    peer.finish();
    db.read().unwrap().check_counter(2);
    drop(db);
    App::check_integrity(&file.path).unwrap();
}

#[test]
fn close_during_a_peers_write() {
    if let Some(path) = Peer::child_path() {
        let db = App::shared(&path);
        Peer::pause("open");
        // The parent is in a write, which this must not wait for.
        db.close().unwrap();
        Peer::pause("closed");
        return;
    }

    let file = Fixture::new();
    let db = App::shared(&file.path);
    let mut peer = Peer::spawn("close_during_a_peers_write", &file.path);
    peer.expect("open");
    db.write(|tx| {
        assert!(tx.counters.replace(&0, &Count::new(1))?);
        peer.resume();
        peer.expect("closed");
        Ok::<_, TableErr>(())
    })
    .unwrap();
    peer.finish();

    db.increment();
    db.read().unwrap().check_counter(2);
    db.close().unwrap();
    // The last handle closed with nobody writing, so nothing is left to recover.
    App::read_existing(&file.path).unwrap().check_counter(2);
    App::check_integrity(&file.path).unwrap();
}

#[test]
fn concurrent_writers() {
    if let Some(path) = Peer::child_path() {
        Peer::pause("ready");
        let db = App::shared(&path);
        Peer::pause("open");
        for _ in 0..App::WRITES {
            db.increment();
        }
        Peer::pause("incremented");
        for key in 0..App::WRITES {
            db.write(|tx| tx.entries.insert(&key, &Count::new(key)))
                .unwrap();
        }
        Peer::pause("inserted");
        let won = db.claim_unique_value(1);
        Peer::pause(if won { "won" } else { "lost" });
        return;
    }

    let file = Fixture::new();
    let mut peer = Peer::spawn("concurrent_writers", &file.path);
    peer.expect("ready");
    peer.resume();
    let db = App::shared(&file.path);
    peer.expect("open");

    // First contend for one row, then write to different tables.
    for (phase, total) in [
        ("incremented", 2 * App::WRITES),
        ("inserted", 3 * App::WRITES),
    ] {
        peer.resume();
        for _ in 0..App::WRITES {
            db.increment();
        }
        peer.expect(phase);
        db.read().unwrap().check_counter(total);
    }

    peer.resume();
    let won = db.claim_unique_value(2);
    peer.expect(if won { "lost" } else { "won" });
    peer.finish();
    drop(db);

    let db = App::open_existing(&file.path).unwrap();
    let read = db.read().unwrap();
    read.check_counter(3 * App::WRITES);
    assert_eq!(read.entries.len().unwrap(), App::WRITES);
    assert_eq!(read.counters.len().unwrap(), 2);
    let (winner, _) = read.counters.value().get_owned(&999).unwrap().unwrap();
    assert_eq!(winner, if won { 2 } else { 1 });
    drop((read, db));
    App::check_integrity(&file.path).unwrap();
}

#[test]
fn snapshots_and_reopens_during_commits() {
    if let Some(path) = Peer::child_path() {
        assert!(matches!(
            App::open_existing(&path),
            Err(DatabaseErr::AlreadyOpen)
        ));
        let db = App::shared(&path);
        Peer::pause("open");
        db.write(|tx| {
            assert!(tx.counters.replace(&0, &Count::new(1))?);
            Peer::pause("uncommitted");
            Ok::<_, TableErr>(())
        })
        .unwrap();
        Peer::pause("committed");
        for _ in 0..App::WRITES {
            db.increment();
            Peer::pause("committed");
        }
        return;
    }

    let file = Fixture::new();
    let initial = App::read_existing(&file.path).unwrap();
    let mut peer = Peer::spawn("snapshots_and_reopens_during_commits", &file.path);
    peer.expect("open");
    let db = App::shared(&file.path);
    let old = db.read().unwrap();
    peer.resume();
    peer.expect("uncommitted");
    let during = App::read_existing(&file.path).unwrap();
    db.read().unwrap().check_counter(0);
    peer.resume();
    peer.expect("committed");
    let committed = App::read_existing(&file.path).unwrap();
    db.read().unwrap().check_counter(1);

    // Race each open against exactly one commit, then read it through the same handle.
    for before in 1..=App::WRITES {
        peer.resume();
        let reopened = App::shared(&file.path);
        let read = reopened.read().unwrap();
        let value = read.counters.get(&0).unwrap().unwrap().to_owned().value;
        assert!(
            (before..=before + 1).contains(&value),
            "saw {value} at {before}"
        );
        peer.expect("committed");
        read.check_counter(value);
        reopened.read().unwrap().check_counter(before + 1);
    }
    peer.finish();
    old.check_counter(0);
    db.read().unwrap().check_counter(1 + App::WRITES);
    drop((old, db));

    // First access these tables and indexes after both writers have closed.
    initial.check_counter(0);
    during.check_counter(0);
    committed.check_counter(1);
    App::read_existing(&file.path)
        .unwrap()
        .check_counter(1 + App::WRITES);
    drop((initial, during, committed));
    App::check_integrity(&file.path).unwrap();
}

#[test]
fn locks_follow_the_file_and_outlive_the_handle() {
    if let Some(path) = Peer::child_path() {
        for result in [
            App::read_existing(&path).map(drop),
            App::builder().open_shared_existing(&path).map(drop),
        ] {
            assert!(matches!(
                result,
                Err(SharedOpenErr::Database(DatabaseErr::AlreadyOpen))
            ));
        }
        Peer::pause("excluded");
        let db = App::shared(&path);
        drop(App::shared(&path));
        let old = db.read().unwrap();
        Peer::pause("open");
        db.increment();
        drop(db);
        Peer::pause("snapshot");
        old.check_counter(0);
        return;
    }

    let file = Fixture::new();
    let alias = file.path.with_extension("link");
    let moved = file.path.with_extension("moved");
    #[cfg(windows)]
    const ERROR_INVALID_FUNCTION: i32 = 1;
    #[cfg(windows)]
    const ERROR_NOT_SUPPORTED: i32 = 50;
    let alias = match fs::hard_link(&file.path, &alias) {
        Ok(()) => Some(alias),
        Err(error) if error.kind() == io::ErrorKind::Unsupported => None,
        #[cfg(windows)]
        Err(error)
            if matches!(
                error.raw_os_error(),
                Some(ERROR_INVALID_FUNCTION | ERROR_NOT_SUPPORTED)
            ) =>
        {
            None
        }
        Err(error) => panic!("could not create test hard link: {error}"),
    };
    let exclusive = App::open_existing(alias.as_deref().unwrap_or(&file.path)).unwrap();
    let mut peer = Peer::spawn("locks_follow_the_file_and_outlive_the_handle", &file.path);
    peer.expect("excluded");
    drop(exclusive);
    peer.resume();
    peer.expect("open");

    fs::rename(&file.path, &moved).unwrap();
    fs::write(&file.path, b"replacement").unwrap();
    let path = alias.as_deref().unwrap_or(&moved);
    assert!(matches!(
        App::open_existing(path),
        Err(DatabaseErr::AlreadyOpen)
    ));
    assert!(matches!(
        App::check_integrity(&moved),
        Err(DatabaseErr::AlreadyOpen)
    ));
    peer.resume();
    peer.expect("snapshot");
    assert!(matches!(
        App::reconcile(path),
        Err(DatabaseErr::AlreadyOpen)
    ));
    peer.finish();

    assert_eq!(fs::read(&file.path).unwrap(), b"replacement");
    App::open_existing(&moved)
        .unwrap()
        .read()
        .unwrap()
        .check_counter(1);
    App::check_integrity(path).unwrap();
}

#[test]
fn shared_starts_recover_after_a_killed_exclusive_writer() {
    if let Some(path) = Peer::child_path() {
        let db = App::open_existing(&path).unwrap();
        db.increment();
        Peer::pause("committed");
        return;
    }

    let file = Fixture::new();
    let mut peer = Peer::spawn(
        "shared_starts_recover_after_a_killed_exclusive_writer",
        &file.path,
    );
    peer.expect("committed");
    peer.kill();
    assert!(matches!(
        App::builder().open_shared_existing(&file.path),
        Err(SharedOpenErr::RecoveryRequired)
    ));
    thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                let db = App::builder().open_shared_or_create(&file.path).unwrap();
                db.read().unwrap().check_counter(1);
            });
        }
    });
    App::check_integrity(&file.path).unwrap();
}

#[test]
fn killed_writer() {
    if let Some(path) = Peer::child_path() {
        let db = App::shared(&path);
        db.increment();
        db.write(|tx| {
            assert!(tx.counters.replace(&0, &Count::new(999))?);
            tx.entries.insert(&0, &Count::new(999))?;
            Peer::pause("uncommitted");
            Ok::<_, TableErr>(())
        })
        .unwrap();
        return;
    }

    for keep_open in [true, false] {
        let file = Fixture::new();
        let survivor = keep_open.then(|| App::shared(&file.path));
        let mut peer = Peer::spawn("killed_writer", &file.path);
        peer.expect("uncommitted");
        let snapshot = App::read_existing(&file.path).unwrap();
        peer.kill();

        if let Some(db) = survivor {
            db.read().unwrap().check_counter(1);
            db.increment();
        } else {
            let before = fs::read(&file.path).unwrap();
            for result in [
                App::read_existing(&file.path).map(drop),
                App::builder().open_shared_existing(&file.path).map(drop),
            ] {
                assert!(matches!(result, Err(SharedOpenErr::RecoveryRequired)));
            }
            assert!(before == fs::read(&file.path).unwrap());
        }
        snapshot.check_counter(1);
        drop(snapshot);
        let db = App::open_existing(&file.path).unwrap();
        let read = db.read().unwrap();
        read.check_counter(if keep_open { 2 } else { 1 });
        assert_eq!(read.entries.len().unwrap(), 0);
        drop((read, db));
        App::check_integrity(&file.path).unwrap();
        drop(App::shared(&file.path));
    }
}

struct Fixture {
    path: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(uuid::Uuid::now_v7().to_string());
        fs::create_dir(&dir).unwrap();
        let file = Self {
            path: dir.join("db.redb"),
        };
        let db = App::create_new(&file.path).unwrap();
        db.write(|tx| tx.counters.insert(&0, &Count::new(0)))
            .unwrap();
        file
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(self.path.parent().unwrap());
    }
}

// Re-enter just the current test. Each marked line is a barrier released by one byte on stdin.
struct Peer {
    child: Child,
    output: BufReader<ChildStdout>,
}

impl Peer {
    const PATH: &str = "HOLOBASE_TEST_PEER_PATH";

    fn child_path() -> Option<PathBuf> {
        let path = env::var_os(Self::PATH)?;
        // A deadlocked child must release its locks and unblock the parent.
        thread::spawn(|| {
            thread::sleep(Duration::from_secs(60));
            eprintln!("timed out waiting for the multiprocess test to finish");
            process::exit(1);
        });
        Some(path.into())
    }

    fn pause(state: &str) {
        println!("\npeer {state}");
        io::stdout().flush().unwrap();
        io::stdin().read_exact(&mut [0]).unwrap();
    }

    fn spawn(test: &str, path: &Path) -> Self {
        let mut child = Command::new(env::current_exe().unwrap())
            .args(["--exact", test, "--nocapture"])
            .env(Self::PATH, path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let output = BufReader::new(child.stdout.take().unwrap());
        Self { child, output }
    }

    fn expect(&mut self, state: &str) {
        for line in self.output.by_ref().lines() {
            if let Some(event) = line.unwrap().strip_prefix("peer ") {
                assert_eq!(event, state);
                return;
            }
        }
        panic!(
            "peer exited before {state}: {:?}",
            self.child.wait().unwrap()
        );
    }

    fn resume(&mut self) {
        self.child.stdin.as_mut().unwrap().write_all(&[1]).unwrap();
    }

    fn finish(mut self) {
        self.resume();
        assert!(self.child.wait().unwrap().success());
    }

    fn kill(mut self) {
        self.child.kill().unwrap();
        assert!(!self.child.wait().unwrap().success());
    }
}

impl Drop for Peer {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
