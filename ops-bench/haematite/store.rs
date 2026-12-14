//! The trials share a storage budget but never a data directory.
use haematite::{
    Database, DatabaseConfig, NodeCacheBudget, ReclaimStart, Retention, RuntimeOptions,
};
use std::{fs::DirBuilder, os::unix::fs::DirBuilderExt, path::Path, time::Duration};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub const fn runtime() -> RuntimeOptions {
    RuntimeOptions {
        long_wait_interval: Duration::from_secs(5),
        reclaim_start: ReclaimStart::AtOpen,
    }
}

pub fn create(dir: &Path, child: &str) -> Result<Database> {
    DirBuilder::new().mode(0o700).create(dir)?;
    Ok(Database::create(
        DatabaseConfig {
            data_dir: dir.join(child),
            shard_count: 1,
            distributed: None,
            executor_threads: Some(1),
            node_cache_budget: Some(NodeCacheBudget::bytes(1024 * 1024)?),
            retention: Retention::KeepAll,
        },
        runtime(),
    )?)
}
