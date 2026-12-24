#![allow(dead_code)]

use holobase::holobase;

#[holobase(admitted)]
struct AdmissionOnly {
    value: u64,
}

#[holobase]
struct NormalField {
    nested: AdmissionOnly,
}

#[holobase]
struct PayloadField {
    #[holobase(payload)]
    nested: AdmissionOnly,
}

fn main() {}
