// cargo bench \
//   --manifest-path redbdber/Cargo.toml \
//   --bench key_codecs \
//   -- \
//   --sample-size 50 \
//   --measurement-time 5 \
//   --warm-up-time 3
// miniserve -p 8000 /workspac/project-mono-repo/redbdber/target/criterion
#[path = "../src/redb_backend/key.rs"]
#[allow(dead_code)]
mod redb_backend_key;

use criterion::{
    BatchSize, BenchmarkGroup, Criterion, Throughput, criterion_group, criterion_main,
    measurement::WallTime,
};
use redb::ReadableDatabase;
use redb_backend_key::{DbKey, Key, codec};
use std::{cmp::Ordering, hint::black_box};

const ROW_COUNT: u64 = 10_000;
const DATABASE_QUEUE_LENGTH: usize = 256;
const QUEUE_LENGTHS: [usize; 4] = [0, 32, 256, 4096];

const POSTCARD_TABLE: redb::TableDefinition<Key<PostcardJob>, u64> =
    redb::TableDefinition::new("postcard_jobs");

const RKYV_DEFAULT_TABLE: redb::TableDefinition<Key<RkyvJobDefault>, u64> =
    redb::TableDefinition::new("rkyv_default_jobs");

const RKYV_ARCHIVED_TABLE: redb::TableDefinition<Key<RkyvJobArchived>, u64> =
    redb::TableDefinition::new("rkyv_archived_jobs");

#[derive(Clone, Copy)]
struct JobParts {
    id: u64,
    run_at_ms: u64,
    priority: u16,
    queue_length: usize,
    queue_seed: u64,
}

#[derive(Clone, Copy)]
enum CompareCase {
    EarlyExit,
    MiddleExit,
    LateExit,
    EqualKey,
}

impl CompareCase {
    const ALL: [Self; 4] = [
        Self::EarlyExit,
        Self::MiddleExit,
        Self::LateExit,
        Self::EqualKey,
    ];

    const fn name(self) -> &'static str {
        match self {
            Self::EarlyExit => "early_exit",
            Self::MiddleExit => "middle_exit",
            Self::LateExit => "late_exit",
            Self::EqualKey => "equal_key",
        }
    }

    const fn parts(self, queue_length: usize) -> (JobParts, JobParts) {
        match self {
            Self::EarlyExit => (
                JobParts {
                    id: 100,
                    run_at_ms: 1_725_000_000_000,
                    priority: 8,
                    queue_length,
                    queue_seed: 1,
                },
                JobParts {
                    id: 100,
                    run_at_ms: 1_725_000_000_001,
                    priority: 8,
                    queue_length,
                    queue_seed: 2,
                },
            ),
            Self::MiddleExit => (
                JobParts {
                    id: 100,
                    run_at_ms: 1_725_000_000_000,
                    priority: 9,
                    queue_length,
                    queue_seed: 1,
                },
                JobParts {
                    id: 100,
                    run_at_ms: 1_725_000_000_000,
                    priority: 8,
                    queue_length,
                    queue_seed: 2,
                },
            ),
            Self::LateExit => (
                JobParts {
                    id: 100,
                    run_at_ms: 1_725_000_000_000,
                    priority: 8,
                    queue_length,
                    queue_seed: 1,
                },
                JobParts {
                    id: 101,
                    run_at_ms: 1_725_000_000_000,
                    priority: 8,
                    queue_length,
                    queue_seed: 2,
                },
            ),
            Self::EqualKey => (
                JobParts {
                    id: 100,
                    run_at_ms: 1_725_000_000_000,
                    priority: 8,
                    queue_length,
                    queue_seed: 1,
                },
                JobParts {
                    id: 100,
                    run_at_ms: 1_725_000_000_000,
                    priority: 8,
                    queue_length,
                    queue_seed: 2,
                },
            ),
        }
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct PostcardJob {
    id: u64,
    run_at_ms: u64,
    priority: u16,
    queue: String,
}

impl PostcardJob {
    fn from_parts(parts: JobParts) -> Self {
        Self {
            id: parts.id,
            run_at_ms: parts.run_at_ms,
            priority: parts.priority,
            queue: queue_payload(parts.queue_length, parts.queue_seed),
        }
    }
}

impl PartialEq for PostcardJob {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}

impl Eq for PostcardJob {}

impl Ord for PostcardJob {
    fn cmp(&self, other: &Self) -> Ordering {
        self.run_at_ms
            .cmp(&other.run_at_ms)
            .then_with(|| other.priority.cmp(&self.priority))
            .then_with(|| self.id.cmp(&other.id))
    }
}

impl PartialOrd for PostcardJob {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl DbKey for PostcardJob {
    type Codec = codec::Postcard;

    const NAME: &'static str = "benchmark::PostcardJob:v1";
}

#[derive(rkyv::Archive, rkyv::Serialize, rkyv::Deserialize, Debug, Clone)]
struct RkyvJobDefault {
    id: u64,
    run_at_ms: u64,
    priority: u16,
    queue: String,
}

impl RkyvJobDefault {
    fn from_parts(parts: JobParts) -> Self {
        Self {
            id: parts.id,
            run_at_ms: parts.run_at_ms,
            priority: parts.priority,
            queue: queue_payload(parts.queue_length, parts.queue_seed),
        }
    }
}

impl PartialEq for RkyvJobDefault {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}

impl Eq for RkyvJobDefault {}

impl Ord for RkyvJobDefault {
    fn cmp(&self, other: &Self) -> Ordering {
        self.run_at_ms
            .cmp(&other.run_at_ms)
            .then_with(|| other.priority.cmp(&self.priority))
            .then_with(|| self.id.cmp(&other.id))
    }
}

impl PartialOrd for RkyvJobDefault {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl DbKey for RkyvJobDefault {
    type Codec = codec::Rkyv;

    const NAME: &'static str = "benchmark::RkyvJobDefault:v1";
}

#[derive(rkyv::Archive, rkyv::Serialize, rkyv::Deserialize, Debug, Clone)]
struct RkyvJobArchived {
    id: u64,
    run_at_ms: u64,
    priority: u16,
    queue: String,
}

impl RkyvJobArchived {
    fn from_parts(parts: JobParts) -> Self {
        Self {
            id: parts.id,
            run_at_ms: parts.run_at_ms,
            priority: parts.priority,
            queue: queue_payload(parts.queue_length, parts.queue_seed),
        }
    }
}

impl PartialEq for RkyvJobArchived {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}

impl Eq for RkyvJobArchived {}

impl Ord for RkyvJobArchived {
    fn cmp(&self, other: &Self) -> Ordering {
        self.run_at_ms
            .cmp(&other.run_at_ms)
            .then_with(|| other.priority.cmp(&self.priority))
            .then_with(|| self.id.cmp(&other.id))
    }
}

impl PartialOrd for RkyvJobArchived {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl DbKey for RkyvJobArchived {
    type Codec = codec::Rkyv;

    const NAME: &'static str = "benchmark::RkyvJobArchived:v1";

    fn compare_archived(left: &rkyv::Archived<Self>, right: &rkyv::Archived<Self>) -> Ordering
    where
        Self: rkyv::Archive,
        rkyv::Archived<Self>:
            rkyv::Deserialize<Self, rkyv::api::high::HighDeserializer<rkyv::rancor::Error>>,
    {
        left.run_at_ms
            .to_native()
            .cmp(&right.run_at_ms.to_native())
            .then_with(|| right.priority.to_native().cmp(&left.priority.to_native()))
            .then_with(|| left.id.to_native().cmp(&right.id.to_native()))
    }
}

struct BenchmarkDatabase<T: DbKey> {
    _directory: tempfile::TempDir,
    database: redb::Database,
    keys: Vec<Key<T>>,
}

fn queue_payload(length: usize, seed: u64) -> String {
    const ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";

    let mut queue = String::with_capacity(length);

    for offset in 0..length {
        let index = (seed as usize + offset) % ALPHABET.len();
        queue.push(ALPHABET[index] as char);
    }

    queue
}

fn row_parts(id: u64, queue_length: usize) -> JobParts {
    JobParts {
        id,
        run_at_ms: 1_725_000_000_000 + id / 10,
        priority: (id % 32) as u16,
        queue_length,
        queue_seed: id,
    }
}

fn shuffled_keys<T: DbKey>(
    queue_length: usize,
    mut build_job: impl FnMut(JobParts) -> T,
) -> Vec<Key<T>> {
    (0..ROW_COUNT)
        .map(|index| {
            let id = (index * 8_271) % ROW_COUNT;
            Key::from(build_job(row_parts(id, queue_length)))
        })
        .collect()
}

fn encoded_key_bytes<T: DbKey>(key: &Key<T>) -> Vec<u8> {
    let bytes = <Key<T> as redb::Value>::as_bytes(key);
    AsRef::<[u8]>::as_ref(&bytes).to_vec()
}

fn empty_database<T: DbKey>(file_name: &str, keys: Vec<Key<T>>) -> BenchmarkDatabase<T> {
    let directory = tempfile::tempdir().unwrap();
    let database = redb::Database::create(directory.path().join(file_name)).unwrap();

    BenchmarkDatabase {
        _directory: directory,
        database,
        keys,
    }
}

fn empty_postcard_database() -> BenchmarkDatabase<PostcardJob> {
    empty_database(
        "postcard.redb",
        shuffled_keys(DATABASE_QUEUE_LENGTH, PostcardJob::from_parts),
    )
}

fn empty_rkyv_default_database() -> BenchmarkDatabase<RkyvJobDefault> {
    empty_database(
        "rkyv_default.redb",
        shuffled_keys(DATABASE_QUEUE_LENGTH, RkyvJobDefault::from_parts),
    )
}

fn empty_rkyv_archived_database() -> BenchmarkDatabase<RkyvJobArchived> {
    empty_database(
        "rkyv_archived.redb",
        shuffled_keys(DATABASE_QUEUE_LENGTH, RkyvJobArchived::from_parts),
    )
}

fn populated_postcard_database() -> BenchmarkDatabase<PostcardJob> {
    let state = empty_postcard_database();
    insert_rows(&state.database, POSTCARD_TABLE, &state.keys);
    state
}

fn populated_rkyv_default_database() -> BenchmarkDatabase<RkyvJobDefault> {
    let state = empty_rkyv_default_database();
    insert_rows(&state.database, RKYV_DEFAULT_TABLE, &state.keys);
    state
}

fn populated_rkyv_archived_database() -> BenchmarkDatabase<RkyvJobArchived> {
    let state = empty_rkyv_archived_database();
    insert_rows(&state.database, RKYV_ARCHIVED_TABLE, &state.keys);
    state
}

fn insert_rows<T: DbKey>(
    database: &redb::Database,
    table_definition: redb::TableDefinition<Key<T>, u64>,
    keys: &[Key<T>],
) {
    let mut transaction = database.begin_write().unwrap();
    transaction.set_durability(redb::Durability::None).unwrap();

    {
        let mut table = transaction.open_table(table_definition).unwrap();

        for (index, key) in keys.iter().enumerate() {
            table.insert(key, &(index as u64)).unwrap();
        }
    }

    transaction.commit().unwrap();
}

fn lookup_rows<T: DbKey>(
    database: &redb::Database,
    table_definition: redb::TableDefinition<Key<T>, u64>,
    keys: &[Key<T>],
) -> u64 {
    let transaction = database.begin_read().unwrap();
    let table = transaction.open_table(table_definition).unwrap();
    let mut checksum = 0_u64;

    for key in keys {
        let value = table.get(key).unwrap().unwrap();
        checksum ^= value.value();
    }

    checksum
}

fn bench_as_bytes<T: DbKey>(group: &mut BenchmarkGroup<'_, WallTime>, name: String, key: &Key<T>) {
    group.bench_function(name, |b| {
        b.iter(|| black_box(<Key<T> as redb::Value>::as_bytes(black_box(key))));
    });
}

fn bench_from_bytes<T: DbKey>(
    group: &mut BenchmarkGroup<'_, WallTime>,
    name: String,
    bytes: &[u8],
) {
    group.bench_function(name, |b| {
        b.iter(|| black_box(<Key<T> as redb::Value>::from_bytes(black_box(bytes))));
    });
}

fn bench_compare<T: DbKey>(
    group: &mut BenchmarkGroup<'_, WallTime>,
    name: String,
    left_bytes: &[u8],
    right_bytes: &[u8],
) {
    group.bench_function(name, |b| {
        b.iter(|| {
            black_box(<Key<T> as redb::Key>::compare(
                black_box(left_bytes),
                black_box(right_bytes),
            ))
        });
    });
}

fn bench_key_as_bytes(c: &mut Criterion) {
    let mut group = c.benchmark_group("key_as_bytes");

    for queue_length in QUEUE_LENGTHS {
        let parts = row_parts(100, queue_length);
        let postcard_key = Key::from(PostcardJob::from_parts(parts));
        let rkyv_default_key = Key::from(RkyvJobDefault::from_parts(parts));
        let rkyv_archived_key = Key::from(RkyvJobArchived::from_parts(parts));

        bench_as_bytes(
            &mut group,
            format!("postcard/queue_{queue_length}"),
            &postcard_key,
        );
        bench_as_bytes(
            &mut group,
            format!("rkyv_default/queue_{queue_length}"),
            &rkyv_default_key,
        );
        bench_as_bytes(
            &mut group,
            format!("rkyv_archived/queue_{queue_length}"),
            &rkyv_archived_key,
        );
    }

    group.finish();
}

fn bench_key_from_bytes(c: &mut Criterion) {
    let mut group = c.benchmark_group("key_from_bytes");

    for queue_length in QUEUE_LENGTHS {
        let parts = row_parts(100, queue_length);
        let postcard_key = Key::from(PostcardJob::from_parts(parts));
        let rkyv_default_key = Key::from(RkyvJobDefault::from_parts(parts));
        let rkyv_archived_key = Key::from(RkyvJobArchived::from_parts(parts));

        let postcard_bytes = encoded_key_bytes(&postcard_key);
        let rkyv_default_bytes = encoded_key_bytes(&rkyv_default_key);
        let rkyv_archived_bytes = encoded_key_bytes(&rkyv_archived_key);

        bench_from_bytes::<PostcardJob>(
            &mut group,
            format!("postcard/queue_{queue_length}"),
            &postcard_bytes,
        );
        bench_from_bytes::<RkyvJobDefault>(
            &mut group,
            format!("rkyv_default/queue_{queue_length}"),
            &rkyv_default_bytes,
        );
        bench_from_bytes::<RkyvJobArchived>(
            &mut group,
            format!("rkyv_archived/queue_{queue_length}"),
            &rkyv_archived_bytes,
        );
    }

    group.finish();
}

fn bench_key_compare(c: &mut Criterion) {
    let mut group = c.benchmark_group("key_compare");

    for queue_length in QUEUE_LENGTHS {
        for compare_case in CompareCase::ALL {
            let (left_parts, right_parts) = compare_case.parts(queue_length);

            let postcard_left = Key::from(PostcardJob::from_parts(left_parts));
            let postcard_right = Key::from(PostcardJob::from_parts(right_parts));
            let rkyv_default_left = Key::from(RkyvJobDefault::from_parts(left_parts));
            let rkyv_default_right = Key::from(RkyvJobDefault::from_parts(right_parts));
            let rkyv_archived_left = Key::from(RkyvJobArchived::from_parts(left_parts));
            let rkyv_archived_right = Key::from(RkyvJobArchived::from_parts(right_parts));

            let postcard_left_bytes = encoded_key_bytes(&postcard_left);
            let postcard_right_bytes = encoded_key_bytes(&postcard_right);
            let rkyv_default_left_bytes = encoded_key_bytes(&rkyv_default_left);
            let rkyv_default_right_bytes = encoded_key_bytes(&rkyv_default_right);
            let rkyv_archived_left_bytes = encoded_key_bytes(&rkyv_archived_left);
            let rkyv_archived_right_bytes = encoded_key_bytes(&rkyv_archived_right);

            bench_compare::<PostcardJob>(
                &mut group,
                format!("postcard/{}/queue_{queue_length}", compare_case.name()),
                &postcard_left_bytes,
                &postcard_right_bytes,
            );
            bench_compare::<RkyvJobDefault>(
                &mut group,
                format!("rkyv_default/{}/queue_{queue_length}", compare_case.name()),
                &rkyv_default_left_bytes,
                &rkyv_default_right_bytes,
            );
            bench_compare::<RkyvJobArchived>(
                &mut group,
                format!("rkyv_archived/{}/queue_{queue_length}", compare_case.name()),
                &rkyv_archived_left_bytes,
                &rkyv_archived_right_bytes,
            );
        }
    }

    group.finish();
}

fn bench_redb_insert(c: &mut Criterion) {
    let mut group = c.benchmark_group("redb_insert");
    group.throughput(Throughput::Elements(ROW_COUNT));

    group.bench_function(format!("postcard/queue_{DATABASE_QUEUE_LENGTH}"), |b| {
        b.iter_batched_ref(
            empty_postcard_database,
            |state| insert_rows(&state.database, POSTCARD_TABLE, &state.keys),
            BatchSize::PerIteration,
        );
    });

    group.bench_function(format!("rkyv_default/queue_{DATABASE_QUEUE_LENGTH}"), |b| {
        b.iter_batched_ref(
            empty_rkyv_default_database,
            |state| insert_rows(&state.database, RKYV_DEFAULT_TABLE, &state.keys),
            BatchSize::PerIteration,
        );
    });

    group.bench_function(
        format!("rkyv_archived/queue_{DATABASE_QUEUE_LENGTH}"),
        |b| {
            b.iter_batched_ref(
                empty_rkyv_archived_database,
                |state| insert_rows(&state.database, RKYV_ARCHIVED_TABLE, &state.keys),
                BatchSize::PerIteration,
            );
        },
    );

    group.finish();
}

fn bench_redb_lookup(c: &mut Criterion) {
    let postcard_database = populated_postcard_database();
    let rkyv_default_database = populated_rkyv_default_database();
    let rkyv_archived_database = populated_rkyv_archived_database();

    let mut group = c.benchmark_group("redb_lookup");
    group.throughput(Throughput::Elements(ROW_COUNT));

    group.bench_function(format!("postcard/queue_{DATABASE_QUEUE_LENGTH}"), |b| {
        b.iter(|| {
            black_box(lookup_rows(
                black_box(&postcard_database.database),
                POSTCARD_TABLE,
                black_box(&postcard_database.keys),
            ))
        });
    });

    group.bench_function(format!("rkyv_default/queue_{DATABASE_QUEUE_LENGTH}"), |b| {
        b.iter(|| {
            black_box(lookup_rows(
                black_box(&rkyv_default_database.database),
                RKYV_DEFAULT_TABLE,
                black_box(&rkyv_default_database.keys),
            ))
        });
    });

    group.bench_function(
        format!("rkyv_archived/queue_{DATABASE_QUEUE_LENGTH}"),
        |b| {
            b.iter(|| {
                black_box(lookup_rows(
                    black_box(&rkyv_archived_database.database),
                    RKYV_ARCHIVED_TABLE,
                    black_box(&rkyv_archived_database.keys),
                ))
            });
        },
    );

    group.finish();
}

criterion_group!(
    benches,
    bench_key_as_bytes,
    bench_key_from_bytes,
    bench_key_compare,
    bench_redb_insert,
    bench_redb_lookup
);
criterion_main!(benches);
