#![allow(dead_code)]

use redbdber::__private::rkyv;
use redbdber::redbdber;

#[derive(rkyv::Archive, rkyv::Serialize, rkyv::Deserialize, redbdber::RkyvAdmitted)]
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
