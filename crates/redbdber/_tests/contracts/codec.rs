//! RedbDber Contracts - Codec behavior
//! =====================================
//!
//! Exercises storage codecs through the downstream public API.

use core::{
    mem::size_of_val,
    num::{
        NonZeroI8, NonZeroI16, NonZeroI32, NonZeroI64, NonZeroI128, NonZeroU8, NonZeroU16,
        NonZeroU32, NonZeroU64, NonZeroU128,
    },
    ops::Range,
};

use redbdber::{
    logical::{CodecPhase, Storable},
    redbdber,
};

#[redbdber]
#[derive(Debug, PartialEq)]
struct Record {
    id: u64,
    name: String,
    tags: Vec<String>,
}

#[redbdber(newtype)]
#[derive(Debug, PartialEq, Eq)]
struct UserId(u64);

#[redbdber(newtype)]
#[derive(Debug, PartialEq, Eq)]
struct NamedUserId {
    value: u64,
}

#[redbdber]
#[derive(Debug, PartialEq)]
struct F32ArchiveRoot {
    value: f32,
}

#[redbdber]
#[derive(Debug, PartialEq)]
struct F64ArchiveRoot {
    value: f64,
}

#[redbdber]
#[derive(Debug, PartialEq, Eq)]
struct NonZeroArchiveRoot {
    unsigned_8: NonZeroU8,
    unsigned_16: NonZeroU16,
    unsigned_32: NonZeroU32,
    unsigned_64: NonZeroU64,
    unsigned_128: NonZeroU128,
    signed_8: NonZeroI8,
    signed_16: NonZeroI16,
    signed_32: NonZeroI32,
    signed_64: NonZeroI64,
    signed_128: NonZeroI128,
}

#[redbdber]
#[derive(Debug, PartialEq, Eq)]
struct NonZeroU32ArchiveRoot {
    value: NonZeroU32,
}

#[redbdber]
#[derive(Debug, PartialEq, Eq)]
struct BoxedU32ArchiveRoot {
    value: Box<u32>,
}

#[redbdber]
#[derive(Debug, PartialEq, Eq)]
struct BoxedBoolArchiveRoot {
    value: Box<bool>,
}

#[redbdber]
#[derive(Debug, PartialEq, Eq)]
struct BoxedNonZeroArchiveRoot {
    value: Box<NonZeroU32>,
}

fn assert_view_rejected<S: Storable + ?Sized>(bytes: &[u8]) {
    let error = S::view(bytes)
        .err()
        .expect("malformed bytes unexpectedly produced a view");

    assert_eq!(error.phase, CodecPhase::View);
}

fn archived_value_range<T>(value: &T, bytes: &[u8]) -> Range<usize> {
    let start = (value as *const T as usize)
        .checked_sub(bytes.as_ptr() as usize)
        .expect("archived value starts before its byte buffer");
    let range = start..start + size_of_val(value);

    assert!(range.end <= bytes.len());
    range
}

macro_rules! assert_nonzero_root_codec {
    ($nonzero:ty, $primitive:ty, $minimum:expr, $middle:expr, $maximum:expr) => {{
        let width = core::mem::size_of::<$primitive>();
        assert_eq!(<$nonzero as Storable>::fixed_width(), Some(width));

        for value in [
            <$nonzero>::new($minimum).unwrap(),
            <$nonzero>::new($middle).unwrap(),
            <$nonzero>::new($maximum).unwrap(),
        ] {
            let expected = value.get().to_le_bytes();
            let bytes = <$nonzero as Storable>::bytes(&value).unwrap();

            assert_eq!(bytes.len(), width);
            assert_eq!(bytes.as_ref(), expected.as_slice());

            let view = <$nonzero as Storable>::view(expected.as_slice()).unwrap();
            assert_eq!(view, value);
            assert_eq!(<$nonzero as Storable>::to_owned(view).unwrap(), value);
        }

        let valid_bytes = <$nonzero>::new($minimum).unwrap().get().to_le_bytes();
        assert_view_rejected::<$nonzero>(&valid_bytes[..width - 1]);

        let mut too_long = valid_bytes.to_vec();
        too_long.push(0);
        assert_view_rejected::<$nonzero>(&too_long);

        let zero = vec![0; width];
        assert_view_rejected::<$nonzero>(&zero);
    }};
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
#[test]
fn floating_point_roots_preserve_exact_bits_and_bytes() {
    let f32_values = [
        f32::from_bits(0x3fc0_0000),
        f32::from_bits(0xc18a_0000),
        f32::from_bits(0x0000_0000),
        f32::from_bits(0x8000_0000),
        f32::from_bits(0x7f80_0000),
        f32::from_bits(0xff80_0000),
        f32::from_bits(0x7fc0_1234),
        f32::from_bits(0xffc0_5678),
    ];

    for value in f32_values {
        let expected = value.to_bits().to_le_bytes();
        let bytes = <f32 as Storable>::bytes(&value).unwrap();

        assert_eq!(bytes.as_slice(), expected.as_slice());

        let view = <f32 as Storable>::view(bytes.as_slice()).unwrap();
        assert_eq!(view.to_bits(), value.to_bits());
        assert_eq!(
            <f32 as Storable>::to_owned(view).unwrap().to_bits(),
            value.to_bits()
        );

        let root = F32ArchiveRoot { value };
        let bytes = F32ArchiveRoot::bytes(&root).unwrap();
        let view = F32ArchiveRoot::view(bytes.as_ref()).unwrap();
        let owned = F32ArchiveRoot::to_owned(view).unwrap();

        assert_eq!(owned.value.to_bits(), value.to_bits());
    }

    let f64_values = [
        f64::from_bits(0x3ff8_0000_0000_0000),
        f64::from_bits(0xc031_4000_0000_0000),
        f64::from_bits(0x0000_0000_0000_0000),
        f64::from_bits(0x8000_0000_0000_0000),
        f64::from_bits(0x7ff0_0000_0000_0000),
        f64::from_bits(0xfff0_0000_0000_0000),
        f64::from_bits(0x7ff8_0000_1234_5678),
        f64::from_bits(0xfff8_0000_8765_4321),
    ];

    for value in f64_values {
        let expected = value.to_bits().to_le_bytes();
        let bytes = <f64 as Storable>::bytes(&value).unwrap();

        assert_eq!(bytes.as_slice(), expected.as_slice());

        let view = <f64 as Storable>::view(bytes.as_slice()).unwrap();
        assert_eq!(view.to_bits(), value.to_bits());
        assert_eq!(
            <f64 as Storable>::to_owned(view).unwrap().to_bits(),
            value.to_bits()
        );

        let root = F64ArchiveRoot { value };
        let bytes = F64ArchiveRoot::bytes(&root).unwrap();
        let view = F64ArchiveRoot::view(bytes.as_ref()).unwrap();
        let owned = F64ArchiveRoot::to_owned(view).unwrap();

        assert_eq!(owned.value.to_bits(), value.to_bits());
    }
}

#[test]
fn fixed_width_nonzero_roots_enforce_the_codec_contract() {
    assert_nonzero_root_codec!(NonZeroU8, u8, 1, 0x81, u8::MAX);
    assert_nonzero_root_codec!(NonZeroU16, u16, 1, 0x1234, u16::MAX);
    assert_nonzero_root_codec!(NonZeroU32, u32, 1, 0x1234_5678, u32::MAX);
    assert_nonzero_root_codec!(NonZeroU64, u64, 1, 0x0123_4567_89ab_cdef, u64::MAX);
    assert_nonzero_root_codec!(
        NonZeroU128,
        u128,
        1,
        0x0123_4567_89ab_cdef_fedc_ba98_7654_3210,
        u128::MAX
    );

    assert_nonzero_root_codec!(NonZeroI8, i8, i8::MIN, -37, i8::MAX);
    assert_nonzero_root_codec!(NonZeroI16, i16, i16::MIN, -0x1234, i16::MAX);
    assert_nonzero_root_codec!(NonZeroI32, i32, i32::MIN, -0x1234_567, i32::MAX);
    assert_nonzero_root_codec!(NonZeroI64, i64, i64::MIN, -0x0123_4567_89ab_cdef, i64::MAX);
    assert_nonzero_root_codec!(
        NonZeroI128,
        i128,
        i128::MIN,
        -0x0123_4567_89ab_cdef_fedc_ba98_7654_321,
        i128::MAX
    );
}

#[test]
fn one_field_archived_nonzero_root_rejects_zero() {
    let bytes = NonZeroU32ArchiveRoot::bytes(&NonZeroU32ArchiveRoot {
        value: NonZeroU32::new(0x1234_5678).unwrap(),
    })
    .unwrap();
    let value_range = {
        let view = NonZeroU32ArchiveRoot::view(bytes.as_ref()).unwrap();
        archived_value_range(&view.value, bytes.as_ref())
    };
    let mut corrupted = bytes.as_ref().to_vec();
    corrupted[value_range].fill(0);

    assert_view_rejected::<NonZeroU32ArchiveRoot>(&corrupted);
}

#[test]
fn archived_nonzero_fields_reject_zero_representations() {
    let root = NonZeroArchiveRoot {
        unsigned_8: NonZeroU8::new(0x81).unwrap(),
        unsigned_16: NonZeroU16::new(0x1234).unwrap(),
        unsigned_32: NonZeroU32::new(0x1234_5678).unwrap(),
        unsigned_64: NonZeroU64::new(0x0123_4567_89ab_cdef).unwrap(),
        unsigned_128: NonZeroU128::new(0x0123_4567_89ab_cdef_fedc_ba98_7654_3210).unwrap(),
        signed_8: NonZeroI8::new(-37).unwrap(),
        signed_16: NonZeroI16::new(-0x1234).unwrap(),
        signed_32: NonZeroI32::new(-0x1234_567).unwrap(),
        signed_64: NonZeroI64::new(-0x0123_4567_89ab_cdef).unwrap(),
        signed_128: NonZeroI128::new(-0x0123_4567_89ab_cdef_fedc_ba98_7654_321).unwrap(),
    };
    let bytes = NonZeroArchiveRoot::bytes(&root).unwrap();
    let ranges = {
        let view = NonZeroArchiveRoot::view(bytes.as_ref()).unwrap();

        [
            archived_value_range(&view.unsigned_8, bytes.as_ref()),
            archived_value_range(&view.unsigned_16, bytes.as_ref()),
            archived_value_range(&view.unsigned_32, bytes.as_ref()),
            archived_value_range(&view.unsigned_64, bytes.as_ref()),
            archived_value_range(&view.unsigned_128, bytes.as_ref()),
            archived_value_range(&view.signed_8, bytes.as_ref()),
            archived_value_range(&view.signed_16, bytes.as_ref()),
            archived_value_range(&view.signed_32, bytes.as_ref()),
            archived_value_range(&view.signed_64, bytes.as_ref()),
            archived_value_range(&view.signed_128, bytes.as_ref()),
        ]
    };

    for range in ranges {
        let mut corrupted = bytes.as_ref().to_vec();
        corrupted[range].fill(0);

        assert_view_rejected::<NonZeroArchiveRoot>(&corrupted);
    }
}

#[test]
fn raw_byte_roots_borrow_views_and_reconstruct_owned_values() {
    let slice_values: [&[u8]; 4] = [&[], &[0], &[0xff, 0x00, 0x7f], &[1, 2, 0, 3]];

    for value in slice_values {
        let bytes = <[u8] as Storable>::bytes(value).unwrap();
        assert_eq!(bytes, value);
        assert_eq!(bytes.as_ptr(), value.as_ptr());

        let view = <[u8] as Storable>::view(bytes).unwrap();
        assert_eq!(view, value);
        assert_eq!(view.as_ptr(), bytes.as_ptr());
        assert_eq!(<[u8] as Storable>::to_owned(view).unwrap(), value);
    }

    for value in [
        Vec::new(),
        vec![0],
        vec![0xff, 0x00, 0x7f],
        vec![1, 2, 0, 3],
    ] {
        let bytes = <Vec<u8> as Storable>::bytes(&value).unwrap();
        assert_eq!(bytes, value.as_slice());
        assert_eq!(bytes.as_ptr(), value.as_ptr());

        let view = <Vec<u8> as Storable>::view(bytes).unwrap();
        assert_eq!(view, value.as_slice());
        assert_eq!(view.as_ptr(), bytes.as_ptr());
        assert_eq!(<Vec<u8> as Storable>::to_owned(view).unwrap(), value);
    }
}

#[test]
fn archived_boxes_reject_bad_pointers_and_invalid_pointees() {
    let bytes = BoxedU32ArchiveRoot::bytes(&BoxedU32ArchiveRoot {
        value: Box::new(0x1234_5678),
    })
    .unwrap();
    let pointer_range = {
        let view = BoxedU32ArchiveRoot::view(bytes.as_ref()).unwrap();
        archived_value_range(&view.value, bytes.as_ref())
    };
    let mut malformed_pointer = bytes.as_ref().to_vec();
    malformed_pointer[pointer_range].fill(0x7f);
    assert_view_rejected::<BoxedU32ArchiveRoot>(&malformed_pointer);

    let bytes = BoxedBoolArchiveRoot::bytes(&BoxedBoolArchiveRoot {
        value: Box::new(true),
    })
    .unwrap();
    let pointee_range = {
        let view = BoxedBoolArchiveRoot::view(bytes.as_ref()).unwrap();
        archived_value_range(view.value.as_ref(), bytes.as_ref())
    };
    let mut invalid_bool = bytes.as_ref().to_vec();
    invalid_bool[pointee_range].fill(2);
    assert_view_rejected::<BoxedBoolArchiveRoot>(&invalid_bool);

    let bytes = BoxedNonZeroArchiveRoot::bytes(&BoxedNonZeroArchiveRoot {
        value: Box::new(NonZeroU32::new(0x1234_5678).unwrap()),
    })
    .unwrap();
    let pointee_range = {
        let view = BoxedNonZeroArchiveRoot::view(bytes.as_ref()).unwrap();
        archived_value_range(view.value.as_ref(), bytes.as_ref())
    };
    let mut zero_nonzero = bytes.as_ref().to_vec();
    zero_nonzero[pointee_range].fill(0);
    assert_view_rejected::<BoxedNonZeroArchiveRoot>(&zero_nonzero);
}
