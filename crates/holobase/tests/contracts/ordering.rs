//! Holobase Contracts - Structural ordering
//! ==========================================
//!
//! Exercises generated comparison behavior from a downstream crate.

use core::cmp::Ordering;
use holobase::{holobase, logical::Orderable};

#[holobase]
struct DeclaredFields {
    first: u64,
    second: u64,
    #[holobase(payload)]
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

/// Compares the stored bytes like redb does. Comparing the views must agree.
fn compare<T: Orderable>(left: &T, right: &T) -> Ordering {
    let left_bytes = T::bytes(left.as_input()).unwrap();
    let right_bytes = T::bytes(right.as_input()).unwrap();
    let ordering = T::cmp_key(left_bytes.as_ref(), right_bytes.as_ref());
    let left = T::view(left_bytes.as_ref()).unwrap();
    let right = T::view(right_bytes.as_ref()).unwrap();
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
    let payload_only_difference = DeclaredFields {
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
        compare(&first_field_decides, &payload_only_difference),
        Ordering::Equal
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
