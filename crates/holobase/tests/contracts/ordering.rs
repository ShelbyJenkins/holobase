//! Holobase Contracts - Structural ordering
//! ==========================================
//!
//! Exercises generated comparison behavior from a downstream crate.

use core::{cmp::Ordering, marker::PhantomData, num::NonZero};
use holobase::{
    __private::{StoredPart, to_bytes},
    holobase,
    logical::Orderable,
};

#[holobase]
struct DeclaredFields {
    first: u64,
    second: u64,
    cache: Vec<u8>,
}

#[holobase]
enum DeclaredVariants {
    Low,
    Critical(u64, String),
    High(DeclaredFields),
}

#[holobase]
struct FloatFields {
    single: f32,
    double: f64,
}

#[holobase]
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct NoFields {}

#[holobase(newtype)]
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Newtype(u16);

/// Compares the stored bytes like redb does. Comparing the archived values, which an
/// index does, and the views must agree.
fn compare<T: Orderable>(left: &T, right: &T) -> Ordering {
    let left_bytes = T::bytes(left.as_input()).unwrap();
    let right_bytes = T::bytes(right.as_input()).unwrap();
    let ordering = T::cmp_key(left_bytes.as_ref(), right_bytes.as_ref());
    let archived = [left, right].map(|value| to_bytes(value).unwrap());
    let [left, right] = [&archived[0], &archived[1]].map(|bytes| StoredPart::root(bytes).check());
    assert_eq!(T::cmp_archived(left, right), ordering);
    let left = T::view(left_bytes.as_ref());
    let right = T::view(right_bytes.as_ref());
    assert_eq!(T::cmp_view(&left, &right), ordering);

    ordering
}

#[test]
fn struct_fields_compare_ascending_in_declaration_order() {
    let first_field_decides = DeclaredFields {
        first: 1,
        second: 99,
        cache: vec![9],
    };
    let later_first = DeclaredFields {
        first: 2,
        second: 0,
        cache: vec![0],
    };
    let second_field_decides = DeclaredFields {
        first: 1,
        second: 100,
        cache: vec![0],
    };
    let third_field_decides = DeclaredFields {
        first: 1,
        second: 99,
        cache: vec![1, 2, 3],
    };

    assert_eq!(compare(&first_field_decides, &later_first), Ordering::Less);
    assert_eq!(
        compare(&first_field_decides, &second_field_decides),
        Ordering::Less
    );
    assert_eq!(
        compare(&first_field_decides, &third_field_decides),
        Ordering::Greater
    );
}

#[test]
fn enum_variants_and_payloads_compare_in_declaration_order() {
    let critical_first = DeclaredVariants::Critical(1, "z".to_owned());
    let critical_later = DeclaredVariants::Critical(2, "a".to_owned());
    let critical_second_field = DeclaredVariants::Critical(1, "zz".to_owned());

    assert_eq!(
        compare(&DeclaredVariants::Low, &critical_first),
        Ordering::Less
    );
    assert_eq!(
        compare(
            &critical_later,
            &DeclaredVariants::High(DeclaredFields {
                first: 0,
                second: 0,
                cache: Vec::new(),
            }),
        ),
        Ordering::Less
    );
    assert_eq!(compare(&critical_first, &critical_later), Ordering::Less);
    assert_eq!(
        compare(&critical_first, &critical_second_field),
        Ordering::Less
    );
    assert_eq!(
        compare(
            &DeclaredVariants::High(DeclaredFields {
                first: 1,
                second: 99,
                cache: vec![9],
            }),
            &DeclaredVariants::High(DeclaredFields {
                first: 2,
                second: 0,
                cache: vec![0],
            }),
        ),
        Ordering::Less
    );
}

#[test]
fn float_roots_and_archived_fields_follow_total_cmp() {
    let f32_bits = [
        0xffc0_0002,
        0xffc0_0001,
        f32::NEG_INFINITY.to_bits(),
        (-1.5_f32).to_bits(),
        (-0.0_f32).to_bits(),
        0.0_f32.to_bits(),
        1.5_f32.to_bits(),
        f32::INFINITY.to_bits(),
        0x7fc0_0001,
        0x7fc0_0002,
    ];
    let f64_bits = [
        0xfff8_0000_0000_0002,
        0xfff8_0000_0000_0001,
        f64::NEG_INFINITY.to_bits(),
        (-1.5_f64).to_bits(),
        (-0.0_f64).to_bits(),
        0.0_f64.to_bits(),
        1.5_f64.to_bits(),
        f64::INFINITY.to_bits(),
        0x7ff8_0000_0000_0001,
        0x7ff8_0000_0000_0002,
    ];

    for &left_bits in &f32_bits {
        for &right_bits in &f32_bits {
            let left = f32::from_bits(left_bits);
            let right = f32::from_bits(right_bits);
            let expected = left.total_cmp(&right);

            assert_eq!(compare(&left, &right), expected);
            assert_eq!(
                compare(
                    &FloatFields {
                        single: left,
                        double: 0.0,
                    },
                    &FloatFields {
                        single: right,
                        double: 0.0,
                    },
                ),
                expected
            );
        }
    }

    for &left_bits in &f64_bits {
        for &right_bits in &f64_bits {
            let left = f64::from_bits(left_bits);
            let right = f64::from_bits(right_bits);
            let expected = left.total_cmp(&right);

            assert_eq!(compare(&left, &right), expected);
            assert_eq!(
                compare(
                    &FloatFields {
                        single: 0.0,
                        double: left,
                    },
                    &FloatFields {
                        single: 0.0,
                        double: right,
                    },
                ),
                expected
            );
        }
    }
}

/// Compares every pair of the values, alone and as fields.
macro_rules! assert_ordered_like_rust {
    ($($type:ty: $values:expr,)*) => {$({
        #[holobase]
        #[derive(PartialEq, Eq, PartialOrd, Ord)]
        struct Inner {
            value: $type,
        }

        #[holobase]
        #[derive(PartialEq, Eq, PartialOrd, Ord)]
        struct Outer {
            inner: Inner,
            value: $type,
        }

        let values = Vec::<$type>::from_iter($values);
        let mut records = Vec::new();
        for left in &values {
            for right in &values {
                assert_eq!(compare(left, right), left.cmp(right), stringify!($type));
                records.push(Outer {
                    inner: Inner { value: left.clone() },
                    value: right.clone(),
                });
            }
        }
        for left in &records {
            for right in &records {
                assert_eq!(compare(left, right), left.cmp(right), stringify!($type));
            }
        }
    })*};
}

/// Compares numbers whose bytes are in another order than the numbers.
macro_rules! assert_numbers_are_ordered {
    ($($number:ident)*) => {$(
        let numbers = [
            <$number>::MIN,
            -1_i8 as $number,
            0,
            1,
            256_u16 as $number,
            <$number>::MAX,
        ];
        assert_ordered_like_rust! {
            $number: numbers,
            NonZero<$number>: numbers.into_iter().filter_map(NonZero::new),
        }
    )*};
}

#[test]
fn types_are_ordered_like_their_rust_values() {
    assert_numbers_are_ordered!(u8 u16 u32 u64 u128 i8 i16 i32 i64 i128);

    let text = String::from;
    assert_ordered_like_rust! {
        bool: [false, true],
        char: ['\0', 'a', 'é', '😀'],
        String: ["", "\0", "a", "aa", "b", "é", "😀"].map(text),
        (): [()],
        PhantomData<u8>: [PhantomData],
        NoFields: [NoFields {}],
        Newtype: [1, 256].map(Newtype),
        Box<i16>: [-1, 1, 256].map(Box::new),
        Option<i16>: [None, Some(-1), Some(1), Some(256)],
        Option<Option<bool>>: [None, Some(None), Some(Some(false)), Some(Some(true))],
        Result<i16, String>: [Ok(-1), Ok(1), Ok(256), Err(text("")), Err(text("a"))],
        [u8; 2]: [[0, 1], [1, 0], [1, 255]],
        [i16; 2]: [[-1, 1], [1, -1], [1, 256], [256, 1]],
        [String; 2]: [["", "b"], ["aa", "a"], ["b", ""]].map(|texts| texts.map(text)),
        Vec<u8>: [vec![], vec![0], vec![0, 0], vec![1]],
        Vec<String>: [vec![], vec![""], vec!["aa"], vec!["aa", ""], vec!["b"]]
            .map(|texts| texts.into_iter().map(text).collect()),
        Vec<Vec<i16>>: [vec![], vec![vec![]], vec![vec![-1, 1]], vec![vec![1]], vec![vec![256]]],
        (i16,): [(-1,), (1,), (256,)],
        (String, i16): [("", 256), ("aa", -1), ("aa", 1), ("b", -1)].map(|(a, b)| (text(a), b)),
        (Option<u8>, char, bool): [(None, 'b', true), (Some(0), 'a', true), (Some(0), 'b', false)],
    }
}
