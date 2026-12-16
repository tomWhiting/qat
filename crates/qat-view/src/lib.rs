//! Display geometry and labels for streaming and paged views.

#![forbid(unsafe_code)]
#![cfg_attr(verus_only, feature(proc_macro_hygiene))]

#[cfg(verus_only)]
use vstd::prelude::*;

pub mod gutter;
pub mod rows;
pub mod screen;
pub mod viewport;
