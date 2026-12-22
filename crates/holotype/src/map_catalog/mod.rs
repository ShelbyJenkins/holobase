// all dead code in this module
#![allow(dead_code)]
use super::*;

mod physical_catalog;
mod physical_types;
mod planned_catalog;

use physical_catalog::*;
use physical_types::*;
use planned_catalog::*;

pub use physical_types::{Index, IndexSet, LogicalType, Physical, Record};

// Record table:
// <{name}:{version}>record:{unindexed_set|indexed_set:[{field}:{set|map},...]|map}
// Index table:
// <{name}:{version}>index:{field}:{set|map}
// first we validate compiled 'declared' tables - compile time errors for invariants.
// test cases ensure and debug_asserts ensure those are ok
// then we validate ondisk tables
// if on disk tables have errs, we still reconcile to provide a decision pathway
// finally we reconcile the two
