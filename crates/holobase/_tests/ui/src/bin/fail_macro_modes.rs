use holobase::holobase;

#[holobase(spec)]
struct SpecMode(u64);

#[holobase(newtype, newtype)]
struct DuplicateNewtype(u64);

#[holobase(admitted, admitted)]
struct DuplicateAdmitted(u64);

#[holobase(admitted, newtype)]
struct ConflictingModes(u64);

#[holobase(admitted,)]
struct TrailingAdmitted(u64);

#[holobase(newtype,)]
struct TrailingNewtype(u64);

fn main() {}
