use holobase::{database, holobase, record_table};

#[holobase]
struct Record {
    id: u64,
    get: u64,
}

record_table!(u64, Record, NoIndexKind, 1, indexes(id));
record_table!(u64, Record, OneFieldTwice, 1, indexes(unique id, many id));
record_table!(u64, Record, FunctionName, 1, indexes(unique r#get));
record_table!(u64, Record, OtherKeyword, 1, index(unique id));

database! { NoTables {} }

fn main() {}
