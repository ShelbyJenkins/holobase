#![allow(dead_code)]

use holobase::holobase;

mod admitted_field {
    #[derive(holobase::RkyvAdmitted)]
    struct Nested {
        #[holobase(payload)]
        value: u64,
    }
}

mod admitted_item {
    #[derive(holobase::RkyvAdmitted)]
    #[holobase(payload)]
    struct Nested {
        value: u64,
    }
}

mod admitted_position {
    #[derive(holobase::RkyvAdmitted)]
    struct Nested {
        #[holobase(0)]
        value: u64,
    }
}

#[holobase(newtype)]
struct Newtype(#[holobase(payload)] u64);

#[holobase(newtype)]
struct PositionedNewtype(#[holobase(0)] u64);

fn main() {}
