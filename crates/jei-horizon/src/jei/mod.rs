//! The game-independent half of the port: recipe reading, the lookup index and JEI's search.
//! Unit tested in `tests` below and in the core crate's mock harness.
#![allow(dead_code)] // shared with the core crate; some helpers serve only its tests
pub mod index;
pub mod model;
pub mod parse;
pub mod search;
