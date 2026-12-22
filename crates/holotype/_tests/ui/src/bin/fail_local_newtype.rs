#![allow(dead_code)]

use holotype::holotype;

fn first() {
    #[holotype(newtype)]
    struct Id(u64);

    let _ = Id(1);
}

fn second() {
    #[holotype(newtype)]
    struct Id(u64);

    let _ = Id(2);
}

fn main() {}
