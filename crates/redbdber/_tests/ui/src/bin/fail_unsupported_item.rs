#![allow(dead_code)]

use redbdber::redbdber;

#[redbdber(unknown)]
type Preserved = u64;

const _: Preserved = 0;

fn main() {}
