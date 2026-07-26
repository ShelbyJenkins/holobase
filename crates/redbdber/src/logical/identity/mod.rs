// Record table:
// <{name}:{version}>record:{unindexed_set|indexed_set:[{field}:{set|map},...]|map}
// Index table:
// <{name}:{version}>index:{field}:{set|map}
// pub mod identity;

// first we validate compiled 'declared' tables - compile time errors for invariants.
// test cases ensure and debug_asserts ensure those are ok
// then we validate ondisk tables
// if on disk tables have errs, we still reconcile to provide a decision pathway
// finally we reconcile the two
