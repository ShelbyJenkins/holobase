use holobase::{holobase, record_table};

#[holobase]
struct Empty {}

#[holobase]
struct Record {
    values: Vec<Box<()>>,
}

#[holobase(newtype)]
struct Key(Option<Vec<Box<[u8; 0]>>>);

record_table!(Vec<Empty>, Record, EmptyElements, 1);
record_table!(Key, Record, WrappedKey, 1);
record_table!(u64, Record, Indexed, 1, indexes(many values));
record_table!(u64, Record, Unique, 1, indexes(unique values));

fn main() {}
