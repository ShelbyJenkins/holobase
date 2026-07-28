#![allow(dead_code)]

use redbdber::redbdber;

#[redbdber(admitted)]
struct AdmissionOnly {
    value: u64,
}

#[redbdber]
struct NormalField {
    nested: AdmissionOnly,
}

#[redbdber]
struct PayloadField {
    #[redbdber(payload)]
    nested: AdmissionOnly,
}

fn main() {}
