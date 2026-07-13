//! RedbDber Contracts - Key ordering
//! ===================================
//!
//! Exercises generated comparison behavior from a downstream crate.

use core::cmp::Ordering;
use redbdber::logical::{KeyBytes, KeyOrd};

#[redbdber::key]
#[derive(Debug, PartialEq)]
struct Composite {
    #[redbdber(2)]
    id: u64,
    #[redbdber(payload)]
    score: f32,
    #[redbdber(0, desc)]
    name: String,
    #[redbdber(1)]
    generation: Option<u64>,
}

#[redbdber::key]
#[derive(Debug, PartialEq)]
enum Ranked {
    #[redbdber(1)]
    Deferred,
    #[redbdber(0)]
    Ready(
        #[redbdber(1)] u64,
        #[redbdber(0, desc)] String,
        #[redbdber(payload)] f32,
    ),
}

#[redbdber::key(newtype)]
struct UserId(u64);

fn compare<T: KeyOrd<Input = T>>(left: &T, right: &T) -> Ordering {
    let left = T::bytes(left).unwrap();
    let right = T::bytes(right).unwrap();

    <KeyBytes<T> as redb::Key>::compare(left.as_ref(), right.as_ref())
}

#[test]
fn generated_keys_compare_in_resolved_projection_order() {
    let first = Composite {
        id: 9,
        score: 1.0,
        name: "z".to_owned(),
        generation: None,
    };
    let same_projection = Composite {
        id: 9,
        score: 99.0,
        name: "z".to_owned(),
        generation: None,
    };
    let later_generation = Composite {
        id: 0,
        score: 0.0,
        name: "z".to_owned(),
        generation: Some(1),
    };
    let later_name = Composite {
        id: 0,
        score: 0.0,
        name: "a".to_owned(),
        generation: None,
    };

    assert_eq!(compare(&first, &same_projection), Ordering::Equal);
    assert_eq!(compare(&first, &later_generation), Ordering::Less);
    assert_eq!(compare(&later_generation, &later_name), Ordering::Less);
}

#[test]
fn ranked_enums_and_key_newtypes_execute_the_declared_order() {
    let ready_z = Ranked::Ready(10, "z".to_owned(), 1.0);
    let ready_a = Ranked::Ready(1, "a".to_owned(), 2.0);

    assert_eq!(compare(&ready_z, &ready_a), Ordering::Less);
    assert_eq!(compare(&ready_a, &Ranked::Deferred), Ordering::Less);
    assert_eq!(compare(&UserId(1), &UserId(2)), Ordering::Less);
}
