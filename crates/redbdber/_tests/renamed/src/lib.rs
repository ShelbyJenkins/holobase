use my_redbdber::redbdber;

#[redbdber]
pub struct Record {
    id: u64,
}

#[redbdber(admitted)]
pub struct NestedOnly {
    value: u64,
}

mod facade {
    pub use my_redbdber::redbdber;
}

#[facade::redbdber]
pub struct ReexportedMacro {
    id: u64,
}
