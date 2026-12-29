use r#type::{database, holobase, record_table};

#[holobase]
pub struct r#Record {
    id: u64,
    tag: Tag,
}

#[holobase]
pub enum r#Tag {
    Value(u64),
}

record_table!(u64, Record, pub Records, 1, indexes(unique id));

database! {
    pub r#AppDatabase<1> {
        records: Records<1>,
    }
}
