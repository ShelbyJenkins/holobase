#![allow(dead_code)]

use holobase::holobase;

#[holobase(unknown)]
struct Preserved;

const _: Option<Preserved> = None;

fn main() {}
