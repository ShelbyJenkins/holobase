use super::{CodecPhase, Storable, StorableAccess, StorableBytes};
use rkyv::{Archive, Deserialize, Serialize};

// ------------------------------------------------------------------------ //
// Nested-only payload types: rkyv's derives + `#[derive(RkyvAdmitted)]`.
// They are admitted so they can appear inside stored types, but get no
// `Storable` impl of their own.
// ------------------------------------------------------------------------ //

use super::RkyvAdmitted;

#[derive(Archive, Serialize, Deserialize, RkyvAdmitted, Debug, PartialEq)]
struct Inner {
    id: u16,
    name: String,
}

#[derive(Archive, Serialize, Deserialize, RkyvAdmitted, Debug, PartialEq)]
enum Status {
    Idle,
    Retry { after_ms: u64 },
    Failed(String),
}

// ------------------------------------------------------------------------ //
// A root table-column payload type: `#[redbdber::Storable]` injects rkyv's
// derives + `#[rkyv(crate = ::redbdber::rkyv)]`, emits admission, and emits
// the direct `Storable` impl.
// ------------------------------------------------------------------------ //

#[redbdber::Storable]
#[derive(Debug, PartialEq)]
struct MyType {
    time: u64,
    label: String,
    tags: Vec<String>,
    inner: Inner,
    status: Status,
    maybe: Option<u32>,
    raw: [u8; 4],
}

// Optional native-newtype coverage for the new native path.
#[redbdber::NewType]
#[derive(Debug, PartialEq, Eq)]
struct UserId(u64);

fn sample() -> MyType {
    MyType {
        time: 1_720_000_000_000,
        label: "hello".to_owned(),
        tags: vec!["a".to_owned(), "b".to_owned()],
        inner: Inner {
            id: 7,
            name: "seven".to_owned(),
        },
        status: Status::Retry { after_ms: 250 },
        maybe: Some(9),
        raw: [1, 2, 3, 4],
    }
}

// ------------------------------------------------------------------------ //
// Native path
// ------------------------------------------------------------------------ //

#[test]
fn u64_round_trips() {
    let bytes = <u64 as Storable>::bytes(&42).unwrap();
    assert_eq!(bytes, 42u64.to_le_bytes());

    let view = <u64 as Storable>::view(&bytes).unwrap();
    assert_eq!(view, 42);

    let owned = <u64 as Storable>::to_owned(view).unwrap();
    assert_eq!(owned, 42);

    assert_eq!(<u64 as Storable>::fixed_width(), Some(8));
}

#[test]
fn native_newtype_round_trips_by_delegating_to_repr() {
    let value = UserId(42);

    let bytes = UserId::bytes(&value).unwrap();
    assert_eq!(bytes, 42u64.to_le_bytes());

    let view = UserId::view(&bytes).unwrap();
    assert_eq!(view, 42);

    let owned = UserId::to_owned(view).unwrap();
    assert_eq!(owned, value);

    assert_eq!(UserId::fixed_width(), Some(8));
}

#[test]
fn u64_view_rejects_wrong_length() {
    let error = <u64 as Storable>::view(&[0; 3]).unwrap_err();
    assert_eq!(error.phase, CodecPhase::View);
}

// ------------------------------------------------------------------------ //
// rkyv path, entirely via `#[redbdber::Storable]`
// ------------------------------------------------------------------------ //

#[test]
fn rkyv_round_trips_with_zero_copy_view() {
    let value = sample();

    let bytes = MyType::bytes(&value).unwrap();
    let view = MyType::view(bytes.as_ref()).unwrap();

    // Partial, zero-copy access on the archived view.
    assert_eq!(view.time.to_native(), value.time);
    assert_eq!(view.label.as_str(), "hello");
    assert_eq!(view.tags.len(), 2);
    assert_eq!(view.inner.name.as_str(), "seven");
    assert_eq!(view.raw, [1, 2, 3, 4]);

    let owned = MyType::to_owned(view).unwrap();
    assert_eq!(owned, value);
}

#[test]
fn rkyv_view_rejects_malformed_bytes() {
    // `view` is fallible: garbage fails bytecheck validation, it must not panic.
    let error = MyType::view(&[0xAB; 5]).unwrap_err();
    assert_eq!(error.phase, CodecPhase::View);
}

// ------------------------------------------------------------------------ //
// redb::Value compatibility via the wrapper
// ------------------------------------------------------------------------ //

#[test]
fn storable_bytes_is_a_redb_value() {
    use redb::{Database, ReadableDatabase, TableDefinition, backends::InMemoryBackend};

    // redb's own `u64` in key position (ordering is deferred on our side);
    // `StorableBytes<MyType>` in value position.
    const TABLE: TableDefinition<u64, StorableBytes<MyType>> = TableDefinition::new("my-type-v0");

    let db = Database::builder()
        .create_with_backend(InMemoryBackend::new())
        .unwrap();

    let value = sample();

    let write = db.begin_write().unwrap();
    {
        let mut table = write.open_table(TABLE).unwrap();
        let bytes = MyType::bytes(&value).unwrap();
        table.insert(&7, bytes.as_ref()).unwrap();
    }
    write.commit().unwrap();

    let read = db.begin_read().unwrap();
    let table = read.open_table(TABLE).unwrap();
    let access = StorableAccess::new(table.get(&7).unwrap().unwrap());

    let view = access.view().unwrap();
    assert_eq!(view.time.to_native(), value.time);
    assert_eq!(view.label.as_str(), "hello");

    assert_eq!(access.to_owned().unwrap(), value);
}
