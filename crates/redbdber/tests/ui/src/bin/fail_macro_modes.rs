use redbdber::redbdber;

#[redbdber(spec)]
struct SpecMode(u64);

#[redbdber(newtype, newtype)]
struct DuplicateNewtype(u64);

#[redbdber(admitted, admitted)]
struct DuplicateAdmitted(u64);

#[redbdber(admitted, newtype)]
struct ConflictingModes(u64);

#[redbdber(admitted,)]
struct TrailingAdmitted(u64);

#[redbdber(newtype,)]
struct TrailingNewtype(u64);

fn main() {}
