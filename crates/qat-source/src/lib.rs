//! Byte sources and physical line boundaries.

#![forbid(unsafe_code)]
#![cfg_attr(verus_only, feature(proc_macro_hygiene))]

#[cfg(verus_only)]
use vstd::prelude::*;

pub mod lines;
pub mod stream;

#[cfg(unix)]
pub mod pages;
