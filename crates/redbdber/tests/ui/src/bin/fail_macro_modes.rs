use redbdber::redbdber;

#[redbdber(spec)]
struct SpecMode(u64);

#[redbdber(newtype, newtype)]
struct DuplicateNewtype(u64);

fn main() {}
