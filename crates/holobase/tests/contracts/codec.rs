//! Holobase Contracts - Codec behavior
//! =====================================
//!
//! Exercises storage codecs through the downstream public API.

use core::num::{
    NonZeroI8, NonZeroI16, NonZeroI32, NonZeroI64, NonZeroI128, NonZeroU8, NonZeroU16, NonZeroU32,
    NonZeroU64, NonZeroU128,
};

use holobase::{
    holobase,
    logical::{CodecPhase, Storable},
};

#[holobase(newtype)]
#[derive(Debug, PartialEq, Eq)]
struct UserId(u64);

#[holobase(newtype)]
#[derive(Debug, PartialEq, Eq)]
struct NamedUserId {
    value: u64,
}

#[holobase]
#[derive(Debug, PartialEq)]
struct F32ArchiveRoot {
    value: f32,
}

#[holobase]
#[derive(Debug, PartialEq)]
struct F64ArchiveRoot {
    value: f64,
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

fn assert_view_rejected<S: Storable>(bytes: &[u8]) {
    let error = S::view(bytes)
        .err()
        .expect("malformed bytes unexpectedly produced a view");

    assert_eq!(error.phase, CodecPhase::View);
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
    assert_nonzero_root_codec!(NonZeroI32, i32, i32::MIN, -0x0123_4567, i32::MAX);
    assert_nonzero_root_codec!(NonZeroI64, i64, i64::MIN, -0x0123_4567_89ab_cdef, i64::MAX);
    assert_nonzero_root_codec!(
        NonZeroI128,
        i128,
        i128::MIN,
        -0x0012_3456_789a_bcde_ffed_cba9_8765_4321,
        i128::MAX
    );
}

/// Every file has these bytes. If they change, `Database::FORMAT` has to go up.
#[test]
fn stored_bytes_are_exact() {
    let value = (
        258,
        Some("a".to_owned()),
        vec!["bc".to_owned(), String::new()],
    );
    assert_eq!(
        <(u16, Option<String>, Vec<String>)>::bytes(&value).unwrap(),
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
