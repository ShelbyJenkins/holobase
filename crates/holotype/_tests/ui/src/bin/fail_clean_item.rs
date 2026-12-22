#![allow(dead_code)]

use holotype::holotype;

#[holotype(unknown)]
struct Preserved;

const _: Option<Preserved> = None;

fn main() {}
