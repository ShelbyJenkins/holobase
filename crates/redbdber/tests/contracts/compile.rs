//! RedbDber Contracts - Valid macro expansion
//! =============================================
//!
//! Compiles path resolution and accepted helper syntax under denied warnings.

#![allow(dead_code)]

#[redbdber::key]
struct Parent(u64);

mod domain {
    #[redbdber::key]
    pub struct Imported(u64);

    pub type Alias = Imported;
}

mod nested {
    use super::domain::Alias as ImportedAlias;

    #[redbdber::key]
    struct Local(u64);

    #[redbdber::key]
    struct ConcretePaths {
        local: self::Local,
        parent: super::Parent,
        imported: ImportedAlias,
    }
}

#[redbdber::key]
struct RepeatedHelpers {
    #[redbdber(0)]
    first: u8,
    #[redbdber(1)]
    second: u16,
    #[redbdber(2)]
    #[redbdber(desc)]
    third: u64,
}
