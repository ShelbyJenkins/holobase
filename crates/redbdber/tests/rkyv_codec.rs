use std::cmp::Ordering;

use redbdber::logical::encoding::rkyv::RkyvCodec;
use redbdber::logical::{CodecPhase, KeyCodec, ValueCodec};

#[redbdber::redbdber(value(encoded))]
#[derive(Debug, Clone, PartialEq, Eq)]
struct Payload {
    id: u64,
    name: String,
    maybe_count: Option<u32>,
    tags: Vec<String>,
    pair: (u8, u16),
    fixed: [u8; 4],
}

#[redbdber::redbdber(key(encoded))]
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct SortKey {
    shard: u64,
    id: u64,
}

#[test]
fn rkyv_codec_round_trips_value() {
    let payload = Payload {
        id: 7,
        name: "scheduled-job".to_owned(),
        maybe_count: Some(3),
        tags: vec!["alpha".to_owned(), "beta".to_owned()],
        pair: (1, 2),
        fixed: [9, 8, 7, 6],
    };

    let bytes =
        <RkyvCodec as ValueCodec<Payload>>::bytes(&payload).expect("payload should serialize");

    let view = <RkyvCodec as ValueCodec<Payload>>::view(bytes.as_ref())
        .expect("serialized payload should validate");

    let owned = <RkyvCodec as ValueCodec<Payload>>::to_owned(view)
        .expect("validated payload should deserialize");

    assert_eq!(owned, payload);
}

#[test]
fn rkyv_codec_reports_view_error_for_malformed_bytes() {
    let err = match <RkyvCodec as ValueCodec<Payload>>::view(&[]) {
        Ok(_) => panic!("empty bytes should not validate as Payload"),
        Err(err) => err,
    };

    assert_eq!(err.phase, CodecPhase::View);
}

#[test]
fn rkyv_key_compare_matches_logical_ord() {
    let keys = [
        SortKey { shard: 0, id: 0 },
        SortKey { shard: 0, id: 1 },
        SortKey { shard: 1, id: 0 },
        SortKey { shard: 1, id: 9 },
    ];

    for left in &keys {
        for right in &keys {
            let left_bytes =
                <RkyvCodec as ValueCodec<SortKey>>::bytes(left).expect("left key should serialize");
            let right_bytes = <RkyvCodec as ValueCodec<SortKey>>::bytes(right)
                .expect("right key should serialize");

            let archived_order = <RkyvCodec as KeyCodec<SortKey>>::compare(
                left_bytes.as_ref(),
                right_bytes.as_ref(),
            );

            assert_eq!(archived_order, left.cmp(right));
        }
    }
}

#[test]
fn rkyv_key_compare_panics_for_malformed_bytes() {
    let panic = std::panic::catch_unwind(|| {
        let _ = <RkyvCodec as KeyCodec<SortKey>>::compare(&[], &[]);
    });

    assert!(panic.is_err());
}

#[test]
fn rkyv_key_compare_returns_all_orderings() {
    let low = SortKey { shard: 0, id: 1 };
    let same = SortKey { shard: 0, id: 1 };
    let high = SortKey { shard: 2, id: 0 };

    let low_bytes =
        <RkyvCodec as ValueCodec<SortKey>>::bytes(&low).expect("low key should serialize");
    let same_bytes =
        <RkyvCodec as ValueCodec<SortKey>>::bytes(&same).expect("same key should serialize");
    let high_bytes =
        <RkyvCodec as ValueCodec<SortKey>>::bytes(&high).expect("high key should serialize");

    assert_eq!(
        <RkyvCodec as KeyCodec<SortKey>>::compare(low_bytes.as_ref(), high_bytes.as_ref()),
        Ordering::Less
    );
    assert_eq!(
        <RkyvCodec as KeyCodec<SortKey>>::compare(high_bytes.as_ref(), low_bytes.as_ref()),
        Ordering::Greater
    );
    assert_eq!(
        <RkyvCodec as KeyCodec<SortKey>>::compare(low_bytes.as_ref(), same_bytes.as_ref()),
        Ordering::Equal
    );
}
