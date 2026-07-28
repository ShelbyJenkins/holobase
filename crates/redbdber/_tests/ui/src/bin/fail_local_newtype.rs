#![allow(dead_code)]

use redbdber::redbdber;

fn first() {
    #[redbdber(newtype)]
    struct Id(u64);

    let _ = Id(1);
}

fn second() {
    #[redbdber(newtype)]
    struct Id(u64);

    let _ = Id(2);
}

fn main() {}
