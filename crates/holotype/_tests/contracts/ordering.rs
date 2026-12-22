//! Holotype Contracts - Structural ordering
//! ==========================================
//!
//! Exercises generated comparison behavior from a downstream crate.

use core::{
    cmp::Ordering,
    marker::PhantomData,
    num::{
        NonZeroI8, NonZeroI16, NonZeroI32, NonZeroI64, NonZeroI128, NonZeroU8, NonZeroU16,
        NonZeroU32, NonZeroU64, NonZeroU128,
    },
};
use holotype::{logical::Storable, holotype};

#[holotype]
struct DeclaredFields {
    first: u64,
    second: u64,
    #[holotype(payload)]
    cache: Vec<u8>,
}

#[holotype]
struct CustomFields {
    #[holotype(1)]
    first: u64,
    #[holotype(0)]
    second: u64,
}

#[holotype]
enum DeclaredVariants {
    Low,
    Critical(u64, String, #[holotype(payload)] f32),
    High {
        tenant: u64,
        deadline: u64,
        #[holotype(payload)]
        data: Vec<u8>,
    },
}

#[holotype]
enum RankedVariants {
    #[holotype(2)]
    Low,
    #[holotype(0)]
    Critical,
    #[holotype(1)]
    High,
}

#[holotype]
enum PositionedVariantFields {
    Record {
        #[holotype(1)]
        first: u64,
        #[holotype(0)]
        second: u64,
    },
}

#[holotype]
struct DefaultFields {
    first: u64,
    second: u64,
}

#[holotype]
struct ExplicitDefaultFields {
    #[holotype(0)]
    first: u64,
    #[holotype(1)]
    second: u64,
}

#[holotype]
struct PositionedPayload {
    #[holotype(1)]
    first: u64,
    #[holotype(payload)]
    cache: Vec<u8>,
    #[holotype(0)]
    second: u64,
}

#[holotype]
struct PayloadOnly {
    #[holotype(payload)]
    bytes: Vec<u8>,
    #[holotype(payload)]
    measurement: f32,
}

#[holotype(newtype)]
struct UserId(u64);

#[holotype]
struct FloatFields {
    single: f32,
    double: f64,
}

#[holotype]
enum NonZeroFields {
    U8(NonZeroU8),
    U16(NonZeroU16),
    U32(NonZeroU32),
    U64(NonZeroU64),
    U128(NonZeroU128),
    I8(NonZeroI8),
    I16(NonZeroI16),
    I32(NonZeroI32),
    I64(NonZeroI64),
    I128(NonZeroI128),
}

#[holotype]
struct ByteSequenceField {
    bytes: Vec<u8>,
}

struct UnrelatedMarker;
struct OtherUnrelatedMarker;

#[holotype]
struct MarkerFields {
    first: PhantomData<UnrelatedMarker>,
    second: PhantomData<OtherUnrelatedMarker>,
    value: u64,
}

#[holotype]
struct ResultField(Result<u16, i16>);

#[holotype]
struct BoxedField(Box<u64>);

#[holotype]
struct BoxedFieldWithAllocationNoise {
    #[holotype(payload)]
    allocation_noise: Vec<u8>,
    value: Box<u64>,
}

fn compare<T: Storable<Input = T>>(left: &T, right: &T) -> Ordering {
    let left_bytes = T::bytes(left).unwrap();
    let right_bytes = T::bytes(right).unwrap();
    let left = T::view(left_bytes.as_ref()).unwrap();
    let right = T::view(right_bytes.as_ref()).unwrap();

    T::cmp_view(&left, &right)
}

macro_rules! assert_nonzero_order_agreement {
    ($type:ty, $variant:ident, [$($value:expr),+ $(,)?]) => {{
        let values = [$(
            <$type>::new($value).expect("ordering matrix values are non-zero"),
        )+];

        for &left in &values {
            for &right in &values {
                let expected = left.cmp(&right);

                assert_eq!(
                    compare(&left, &right),
                    expected,
                    "{} root order for {left:?} and {right:?}",
                    stringify!($type),
                );
                assert_eq!(
                    compare(
                        &NonZeroFields::$variant(left),
                        &NonZeroFields::$variant(right),
                    ),
                    expected,
                    "{} archived order for {left:?} and {right:?}",
                    stringify!($type),
                );
            }
        }
    }};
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
fn custom_field_precedence_decides_before_declaration_order() {
    let left = CustomFields {
        first: 99,
        second: 1,
    };
    let right = CustomFields {
        first: 0,
        second: 2,
    };

    assert_eq!(compare(&left, &right), Ordering::Less);
}

#[test]
fn enum_variants_and_payloads_compare_in_declaration_order() {
    let critical_first = DeclaredVariants::Critical(1, "z".to_owned(), 1.0);
    let critical_later = DeclaredVariants::Critical(2, "a".to_owned(), 0.0);
    let critical_second_field = DeclaredVariants::Critical(1, "zz".to_owned(), 9.0);

    assert_eq!(
        compare(&DeclaredVariants::Low, &critical_first),
        Ordering::Less
    );
    assert_eq!(
        compare(
            &critical_later,
            &DeclaredVariants::High {
                tenant: 0,
                deadline: 0,
                data: Vec::new(),
            },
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
            &DeclaredVariants::High {
                tenant: 1,
                deadline: 99,
                data: vec![9],
            },
            &DeclaredVariants::High {
                tenant: 2,
                deadline: 0,
                data: vec![0],
            },
        ),
        Ordering::Less
    );
}

#[test]
fn custom_variant_ranks_replace_declaration_order() {
    assert_eq!(
        compare(&RankedVariants::Critical, &RankedVariants::High),
        Ordering::Less
    );
    assert_eq!(
        compare(&RankedVariants::High, &RankedVariants::Low),
        Ordering::Less
    );
}

#[test]
fn variant_fields_use_their_own_custom_precedence() {
    let left = PositionedVariantFields::Record {
        first: 99,
        second: 1,
    };
    let right = PositionedVariantFields::Record {
        first: 0,
        second: 2,
    };

    assert_eq!(compare(&left, &right), Ordering::Less);
}

#[test]
fn explicit_default_positions_compare_like_an_untagged_twin() {
    let declaration_first = compare(
        &DefaultFields {
            first: 1,
            second: 99,
        },
        &DefaultFields {
            first: 2,
            second: 0,
        },
    );
    let explicit_first = compare(
        &ExplicitDefaultFields {
            first: 1,
            second: 99,
        },
        &ExplicitDefaultFields {
            first: 2,
            second: 0,
        },
    );
    let declaration_second = compare(
        &DefaultFields {
            first: 1,
            second: 2,
        },
        &DefaultFields {
            first: 1,
            second: 3,
        },
    );
    let explicit_second = compare(
        &ExplicitDefaultFields {
            first: 1,
            second: 2,
        },
        &ExplicitDefaultFields {
            first: 1,
            second: 3,
        },
    );

    assert_eq!(declaration_first, Ordering::Less);
    assert_eq!(explicit_first, declaration_first);
    assert_eq!(declaration_second, Ordering::Less);
    assert_eq!(explicit_second, declaration_second);
}

#[test]
fn positions_mix_with_payload_without_comparing_payload_values() {
    let first = PositionedPayload {
        first: 99,
        cache: vec![1],
        second: 1,
    };
    let later = PositionedPayload {
        first: 0,
        cache: vec![2],
        second: 2,
    };
    let payload_only_difference = PositionedPayload {
        first: 99,
        cache: vec![8, 9],
        second: 1,
    };

    assert_eq!(compare(&first, &later), Ordering::Less);
    assert_eq!(compare(&first, &payload_only_difference), Ordering::Equal);
}

#[test]
fn payload_only_roots_compare_equal_and_newtypes_delegate() {
    let left = PayloadOnly {
        bytes: vec![1],
        measurement: -0.0,
    };
    let right = PayloadOnly {
        bytes: vec![2, 3],
        measurement: f32::NAN,
    };

    assert_eq!(compare(&left, &right), Ordering::Equal);
    assert_eq!(compare(&UserId(1), &UserId(2)), Ordering::Less);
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

#[test]
fn unsigned_nonzero_roots_and_archived_fields_agree_on_numeric_order() {
    assert_nonzero_order_agreement!(NonZeroU8, U8, [1, u8::MAX]);
    assert_nonzero_order_agreement!(NonZeroU16, U16, [1, 0x00ff, 0x0100, u16::MAX]);
    assert_nonzero_order_agreement!(NonZeroU32, U32, [1, 0x00ff, 0x0100, u32::MAX]);
    assert_nonzero_order_agreement!(NonZeroU64, U64, [1, 0x00ff, 0x0100, u64::MAX]);
    assert_nonzero_order_agreement!(NonZeroU128, U128, [1, 0x00ff, 0x0100, u128::MAX]);
}

#[test]
fn signed_nonzero_roots_and_archived_fields_agree_on_numeric_order() {
    assert_nonzero_order_agreement!(NonZeroI8, I8, [i8::MIN, -1, 1, i8::MAX]);
    assert_nonzero_order_agreement!(
        NonZeroI16,
        I16,
        [i16::MIN, -256, -255, -1, 1, 255, 256, i16::MAX]
    );
    assert_nonzero_order_agreement!(
        NonZeroI32,
        I32,
        [i32::MIN, -256, -255, -1, 1, 255, 256, i32::MAX]
    );
    assert_nonzero_order_agreement!(
        NonZeroI64,
        I64,
        [i64::MIN, -256, -255, -1, 1, 255, 256, i64::MAX]
    );
    assert_nonzero_order_agreement!(
        NonZeroI128,
        I128,
        [i128::MIN, -256, -255, -1, 1, 255, 256, i128::MAX]
    );
}

#[test]
fn raw_byte_slice_roots_compare_lexicographically() {
    let cases: &[(&[u8], &[u8], Ordering)] = &[
        (&[], &[], Ordering::Equal),
        (&[], &[0], Ordering::Less),
        (&[0], &[0xff], Ordering::Less),
        (&[1, 2], &[1, 2, 0], Ordering::Less),
        (&[1, 2], &[1, 3], Ordering::Less),
        (&[1, 0, 0xff], &[1, 0xff, 0], Ordering::Less),
        (&[0xff, 0], &[0xff, 0], Ordering::Equal),
    ];

    for &(left, right, expected) in cases {
        let left = <[u8] as Storable>::view(left).unwrap();
        let right = <[u8] as Storable>::view(right).unwrap();

        assert_eq!(<[u8] as Storable>::cmp_view(&left, &right), expected);
        assert_eq!(
            <[u8] as Storable>::cmp_view(&right, &left),
            expected.reverse()
        );
    }
}

#[test]
fn byte_vector_roots_and_archived_fields_agree_on_lexicographic_order() {
    let roots = [
        vec![],
        vec![0],
        vec![0, 0xff],
        vec![1, 2],
        vec![1, 2, 0],
        vec![1, 3],
        vec![0xff],
        vec![0xff, 0],
    ];
    let archived = roots
        .iter()
        .cloned()
        .map(|bytes| ByteSequenceField { bytes })
        .collect::<Vec<_>>();

    for (left_index, left) in roots.iter().enumerate() {
        for (right_index, right) in roots.iter().enumerate() {
            let expected = left.as_slice().cmp(right.as_slice());

            assert_eq!(compare(left, right), expected);
            assert_eq!(
                compare(&archived[left_index], &archived[right_index]),
                expected,
            );
        }
    }
}

#[test]
fn phantom_fields_are_erased_from_ordering() {
    let low = MarkerFields {
        first: PhantomData,
        second: PhantomData,
        value: 1,
    };
    let same = MarkerFields {
        first: PhantomData,
        second: PhantomData,
        value: 1,
    };
    let high = MarkerFields {
        first: PhantomData,
        second: PhantomData,
        value: 2,
    };

    assert_eq!(compare(&low, &same), Ordering::Equal);
    assert_eq!(compare(&low, &high), Ordering::Less);
    assert_eq!(compare(&high, &low), Ordering::Greater);
}

#[test]
fn result_fields_compare_ok_before_err_then_compare_payloads() {
    let ok_low = ResultField(Ok(1));
    let ok_high = ResultField(Ok(u16::MAX));
    let err_low = ResultField(Err(i16::MIN));
    let err_high = ResultField(Err(i16::MAX));

    for ok in [&ok_low, &ok_high] {
        for err in [&err_low, &err_high] {
            assert_eq!(compare(ok, err), Ordering::Less);
            assert_eq!(compare(err, ok), Ordering::Greater);
        }
    }

    assert_eq!(compare(&ok_low, &ok_high), Ordering::Less);
    assert_eq!(compare(&err_low, &err_high), Ordering::Less);
    assert_eq!(
        compare(&ResultField(Ok(7)), &ResultField(Ok(7))),
        Ordering::Equal,
    );
    assert_eq!(
        compare(&ResultField(Err(-7)), &ResultField(Err(-7))),
        Ordering::Equal,
    );
}

#[test]
fn boxed_fields_compare_pointees_independently_of_allocation() {
    let separately_allocated_left = BoxedField(Box::new(7));
    let separately_allocated_right = BoxedField(Box::new(7));

    assert_eq!(
        compare(&separately_allocated_left, &separately_allocated_right),
        Ordering::Equal,
    );
    assert_eq!(
        compare(&BoxedField(Box::new(6)), &BoxedField(Box::new(7))),
        Ordering::Less,
    );
    assert_eq!(
        compare(&BoxedField(Box::new(7)), &BoxedField(Box::new(6))),
        Ordering::Greater,
    );

    let short_allocation = BoxedFieldWithAllocationNoise {
        allocation_noise: Vec::new(),
        value: Box::new(7),
    };
    let long_allocation = BoxedFieldWithAllocationNoise {
        allocation_noise: vec![0xff; 4096],
        value: Box::new(7),
    };

    assert_eq!(
        compare(&short_allocation, &long_allocation),
        Ordering::Equal,
    );
}
