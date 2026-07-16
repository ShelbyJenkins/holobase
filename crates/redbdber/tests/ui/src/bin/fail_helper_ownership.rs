#![allow(dead_code)]

use redbdber::redbdber;

mod admitted_field {
    #[derive(redbdber::RkyvAdmitted)]
    struct Nested {
        #[redbdber(payload)]
        value: u64,
    }
}

mod admitted_item {
    #[derive(redbdber::RkyvAdmitted)]
    #[redbdber(payload)]
    struct Nested {
        value: u64,
    }
}

mod admitted_position {
    #[derive(redbdber::RkyvAdmitted)]
    struct Nested {
        #[redbdber(0)]
        value: u64,
    }
}

#[redbdber(newtype)]
struct Newtype(#[redbdber(payload)] u64);

#[redbdber(newtype)]
struct PositionedNewtype(#[redbdber(0)] u64);

fn main() {}
