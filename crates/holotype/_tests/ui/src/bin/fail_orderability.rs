#![allow(dead_code)]

use holotype::holotype;

#[holotype(admitted)]
struct AdmissionOnly {
    value: u64,
}

#[holotype]
struct NormalField {
    nested: AdmissionOnly,
}

#[holotype]
struct PayloadField {
    #[holotype(payload)]
    nested: AdmissionOnly,
}

fn main() {}
