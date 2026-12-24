use my_holobase::holobase;

#[holobase]
pub struct Record {
    id: u64,
}

#[holobase(admitted)]
pub struct NestedOnly {
    value: u64,
}

mod facade {
    pub use my_holobase::holobase;
}

#[facade::holobase]
pub struct ReexportedMacro {
    id: u64,
}
