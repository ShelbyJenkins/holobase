#![allow(dead_code)]

use holotype::holotype;

mod admitted_field {
    #[derive(holotype::RkyvAdmitted)]
    struct Nested {
        #[holotype(payload)]
        value: u64,
    }
}

mod admitted_item {
    #[derive(holotype::RkyvAdmitted)]
    #[holotype(payload)]
    struct Nested {
        value: u64,
    }
}

mod admitted_position {
    #[derive(holotype::RkyvAdmitted)]
    struct Nested {
        #[holotype(0)]
        value: u64,
    }
}

#[holotype(newtype)]
struct Newtype(#[holotype(payload)] u64);

#[holotype(newtype)]
struct PositionedNewtype(#[holotype(0)] u64);

fn main() {}
