#![allow(dead_code)]

use holobase::holobase;

#[holobase(unknown)]
type Preserved = u64;

const _: Preserved = 0;

fn main() {}
