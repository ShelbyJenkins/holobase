//! RedbDber Contracts - Codec behavior
//! =====================================
//!
//! Exercises storage codecs through the downstream public API.

use redbdber::logical::Storable;

#[redbdber::value]
#[derive(Debug, PartialEq)]
struct Record {
    id: u64,
    name: String,
    tags: Vec<String>,
}

#[redbdber::value(newtype)]
#[derive(Debug, PartialEq, Eq)]
struct UserId(u64);

#[redbdber::value(newtype)]
#[derive(Debug, PartialEq, Eq)]
struct NamedUserId {
    value: u64,
}

#[test]
fn derived_values_round_trip_through_borrowed_views() {
    let record = Record {
        id: 7,
        name: "Ada".to_owned(),
        tags: vec!["admin".to_owned(), "operator".to_owned()],
    };

    let bytes = Record::bytes(&record).unwrap();
    let view = Record::view(bytes.as_ref()).unwrap();
    let owned = Record::to_owned(view).unwrap();

    assert_eq!(owned, record);
}

#[test]
fn value_newtypes_delegate_the_inner_codec() {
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
