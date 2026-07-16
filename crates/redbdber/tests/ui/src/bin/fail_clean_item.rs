#![allow(dead_code)]

use redbdber::redbdber;

#[redbdber(unknown)]
struct Preserved;

const _: Option<Preserved> = None;

fn main() {}
