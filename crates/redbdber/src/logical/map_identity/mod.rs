// Record table:
// <{name}:{version}>record:{set:[{field}:{set|map},...]|map}
// Index table:
// <{name}:{version}>index:{field}:{set|map}
// pub mod identity;
pub mod index;
pub mod physical;
pub mod record;
pub mod record_id;
pub mod record_set;

use index::*;
use physical::*;
use record::*;
use record_id::*;
use record_set::*;

const SET_KEY: &str = "set";
const MAP_KEY: &str = "map";
