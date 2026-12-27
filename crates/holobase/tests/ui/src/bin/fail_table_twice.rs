use holobase::{database, holobase, record_table};

#[holobase]
struct Record {
    id: u64,
}

record_table!(u64, Record, Records, 1);

database! {
    AppDatabase<1> {
        records: Records<1>,
        others: Records<1>,
    }
}

fn main() {}
