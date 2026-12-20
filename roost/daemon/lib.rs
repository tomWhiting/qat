//! Host process. The launcher supplies discovery registration after binding.
use roost_core::{data, earlier, json, model, source, wire};
use roost_providers::transport;
#[cfg(test)]
use roost_providers::{bridge, codex};
mod host;
pub use host::{Launch, serve, serve_with};
mod device;
pub use device::supervise;
