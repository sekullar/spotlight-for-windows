//! Spotlight 2.0 core: no window, no framework, only the index and the search. Everything here is a port of the 1.x
//! JavaScript (`main.js`) and is checked against it by `tests/js_compat.rs`.

pub mod calc;
pub mod kind;
pub mod scan;
pub mod score;
pub mod search;
pub mod startapps;
pub mod store;
pub mod text;

pub use kind::Kind;
pub use search::{Cmd, Group, Hit, Index, Item};
