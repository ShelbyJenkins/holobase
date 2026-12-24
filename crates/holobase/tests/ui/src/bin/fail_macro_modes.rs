use holobase::holobase;

#[holobase(spec)]
struct SpecMode(u64);

#[holobase(newtype, newtype)]
struct DuplicateNewtype(u64);

#[holobase(newtype,)]
struct TrailingNewtype(u64);

fn main() {}
