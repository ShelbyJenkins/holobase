use my_holotype::holotype;

#[holotype]
pub struct Record {
    id: u64,
}

#[holotype(admitted)]
pub struct NestedOnly {
    value: u64,
}

mod facade {
    pub use my_holotype::holotype;
}

#[facade::holotype]
pub struct ReexportedMacro {
    id: u64,
}
