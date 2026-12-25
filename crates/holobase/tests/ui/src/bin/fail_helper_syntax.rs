#![allow(dead_code)]

use holobase::holobase;

#[holobase]
struct RemovedPayload {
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
struct MalformedMeta {
    #[holobase = 0]
    value: u64,
}

#[holobase]
enum VariantHelper {
    #[holobase(desc)]
    Variant,
}

#[holobase]
#[holobase]
struct RepeatedAttribute {
    value: u64,
}

fn main() {}
