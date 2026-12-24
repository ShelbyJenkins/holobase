use r#type::{database, holobase, record_table};

#[holobase]
pub struct Record {
    id: u64,
}

record_table!(u64, Record, pub Records, 1, indexes(unique id));

database! {
    pub AppDatabase {
        records: Records<1>,
    }
}
