use holotype::holotype;

#[holotype(spec)]
struct SpecMode(u64);

#[holotype(newtype, newtype)]
struct DuplicateNewtype(u64);

#[holotype(admitted, admitted)]
struct DuplicateAdmitted(u64);

#[holotype(admitted, newtype)]
struct ConflictingModes(u64);

#[holotype(admitted,)]
struct TrailingAdmitted(u64);

#[holotype(newtype,)]
struct TrailingNewtype(u64);

fn main() {}
