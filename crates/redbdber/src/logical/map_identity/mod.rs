// Record table:
// <{name}:{version}>record:{single:[{field}:{single|multimap},...]|multimap}
// Index table:
// <{name}:{version}>index:{field}:{single|multimap}
// pub mod identity;
pub mod declaration;
pub mod index;
pub mod physical;
