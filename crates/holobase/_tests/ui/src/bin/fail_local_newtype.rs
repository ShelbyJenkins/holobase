#![allow(dead_code)]

use holobase::holobase;

fn first() {
    #[holobase(newtype)]
    struct Id(u64);

    let _ = Id(1);
}

fn second() {
    #[holobase(newtype)]
    struct Id(u64);

    let _ = Id(2);
}

fn main() {}
