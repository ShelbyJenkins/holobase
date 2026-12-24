#![allow(dead_code)]

use holobase::holobase;

#[holobase]
struct DuplicatePayload {
    #[holobase(payload)]
    #[holobase(payload)]
    value: f32,
}

#[holobase]
struct DescendingHelper {
    #[holobase(desc)]
    value: u64,
}

#[holobase]
struct UnknownHelper {
    #[holobase(unknown)]
    value: u64,
}

#[holobase]
struct EmptyHelper {
    #[holobase()]
    value: u64,
}

#[holobase]
struct MalformedPayload {
    #[holobase(payload = true)]
    value: u64,
}

#[rustfmt::skip]
#[holobase]
struct TrailingPayloadPunctuation {
    #[holobase(payload,)]
    value: u64,
}

#[holobase]
struct MalformedMeta {
    #[holobase = 0]
    value: u64,
}

#[holobase]
enum PayloadVariant {
    #[holobase(payload)]
    Variant,
}

#[holobase]
#[holobase(payload)]
struct PayloadItem {
    value: u64,
}

fn main() {}
