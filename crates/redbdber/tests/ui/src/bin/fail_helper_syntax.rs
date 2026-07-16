#![allow(dead_code)]

use redbdber::redbdber;

#[redbdber]
struct DuplicatePayload {
    #[redbdber(payload)]
    #[redbdber(payload)]
    value: f32,
}

#[redbdber]
struct DescendingHelper {
    #[redbdber(desc)]
    value: u64,
}

#[redbdber]
struct UnknownHelper {
    #[redbdber(unknown)]
    value: u64,
}

#[redbdber]
struct EmptyHelper {
    #[redbdber()]
    value: u64,
}

#[redbdber]
struct MalformedPayload {
    #[redbdber(payload = true)]
    value: u64,
}

#[rustfmt::skip]
#[redbdber]
struct TrailingPayloadPunctuation {
    #[redbdber(payload,)]
    value: u64,
}

#[redbdber]
struct MalformedMeta {
    #[redbdber = 0]
    value: u64,
}

#[redbdber]
enum PayloadVariant {
    #[redbdber(payload)]
    Variant,
}

#[redbdber]
#[redbdber(payload)]
struct PayloadItem {
    value: u64,
}

fn main() {}
