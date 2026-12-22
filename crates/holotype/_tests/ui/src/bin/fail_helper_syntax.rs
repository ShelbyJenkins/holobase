#![allow(dead_code)]

use holotype::holotype;

#[holotype]
struct DuplicatePayload {
    #[holotype(payload)]
    #[holotype(payload)]
    value: f32,
}

#[holotype]
struct DescendingHelper {
    #[holotype(desc)]
    value: u64,
}

#[holotype]
struct UnknownHelper {
    #[holotype(unknown)]
    value: u64,
}

#[holotype]
struct EmptyHelper {
    #[holotype()]
    value: u64,
}

#[holotype]
struct MalformedPayload {
    #[holotype(payload = true)]
    value: u64,
}

#[rustfmt::skip]
#[holotype]
struct TrailingPayloadPunctuation {
    #[holotype(payload,)]
    value: u64,
}

#[holotype]
struct MalformedMeta {
    #[holotype = 0]
    value: u64,
}

#[holotype]
enum PayloadVariant {
    #[holotype(payload)]
    Variant,
}

#[holotype]
#[holotype(payload)]
struct PayloadItem {
    value: u64,
}

fn main() {}
