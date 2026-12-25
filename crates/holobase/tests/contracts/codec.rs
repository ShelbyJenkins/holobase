//! Holobase Contracts - Codec behavior
//! =====================================
//!
//! Exercises storage codecs through the downstream public API.

use core::num::NonZeroU16;

use holobase::{holobase, logical::Storable};

#[holobase(newtype)]
#[derive(Debug, PartialEq, Eq)]
struct UserId(u64);

#[holobase(newtype)]
#[derive(Debug, PartialEq, Eq)]
struct NamedUserId {
    value: u64,
}

#[holobase]
struct StoredRecord {
    id: u32,
    short: String,
    long: String,
    numbers: Vec<u16>,
    #[holobase(payload)]
    choice: StoredChoice,
}

#[holobase]
enum StoredChoice {
    Nothing,
    Amount(u16, i32),
}

#[test]
fn newtypes_delegate_the_inner_codec() {
    let user = UserId(42);
    let named = NamedUserId { value: 42 };
    let native_bytes = <u64 as Storable>::bytes(&42).unwrap();
    let user_bytes = UserId::bytes(&user).unwrap();
    let named_bytes = NamedUserId::bytes(&named).unwrap();

    assert_eq!(user_bytes.as_ref(), native_bytes.as_ref());
    assert_eq!(named_bytes.as_ref(), native_bytes.as_ref());
    assert_eq!(UserId::fixed_width(), <u64 as Storable>::fixed_width());
    assert_eq!(NamedUserId::fixed_width(), <u64 as Storable>::fixed_width());

    let user_view = UserId::view(user_bytes.as_ref()).unwrap();
    let named_view = NamedUserId::view(named_bytes.as_ref()).unwrap();

    assert_eq!(user_view, 42);
    assert_eq!(named_view, 42);
    assert_eq!(UserId::to_owned(user_view).unwrap(), user);
    assert_eq!(NamedUserId::to_owned(named_view).unwrap(), named);
}

/// Every file has these bytes. If they change, `Database::FORMAT` has to go up.
#[test]
fn stored_bytes_are_exact() {
    let value = (
        NonZeroU16::new(258).unwrap(),
        Some("a".to_owned()),
        vec!["bc".to_owned(), String::new()],
    );
    assert_eq!(
        <(NonZeroU16, Option<String>, Vec<String>)>::bytes(&value).unwrap(),
        [2, 1, 2, 1, b'a', 4, 2, b'b', b'c', 0],
    );

    let record = StoredRecord {
        id: 258,
        short: "short".to_owned(),
        long: "more than eight".to_owned(),
        numbers: vec![1, 2],
        choice: StoredChoice::Amount(3, -2),
    };
    assert_eq!(
        StoredRecord::bytes(&record).unwrap().as_ref(),
        [
            b"more than eight".as_slice(),
            &[1, 0, 2, 0],
            &[2, 1, 0, 0],
            b"short\xFF\xFF\xFF",
            &[143, 0, 0, 0, 225, 255, 255, 255],
            &[232, 255, 255, 255, 2, 0, 0, 0],
            &[1, 3, 0, 254, 255, 255, 255],
        ]
        .concat(),
    );
}
