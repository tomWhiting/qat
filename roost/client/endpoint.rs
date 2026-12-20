//! An address belongs to one generation of one project host.
//! Slot numbers, helper calls and drafts never cross this boundary.
use crate::json::Json;
use std::{
    env, io,
    os::unix::{
        fs::{FileTypeExt, MetadataExt},
        net::UnixStream,
    },
    path::{Path, PathBuf},
    time::Duration,
};

#[expect(
    clippy::disallowed_types,
    reason = "one project directory and socket generation per attached host"
)]
type Directory = PathBuf;
#[expect(
    clippy::disallowed_types,
    reason = "one bounded socket identity per address"
)]
type Stamp = String;
#[derive(Clone, Eq, PartialEq, Ord, PartialOrd)]
pub struct Endpoint {
    pub cwd: Directory,
    pub lane: &'static str,
    pub stamp: Stamp,
}
pub fn lane(name: &str) -> io::Result<&'static str> {
    match name {
        "host.sock" => Ok("host.sock"),
        "demo.sock" => Ok("demo.sock"),
        "claude.sock" => Ok("claude.sock"),
        "touchstone.sock" => Ok("touchstone.sock"),
        "codex.sock" => Ok("codex.sock"),
        _ => Err(io::Error::other("invalid Roost endpoint")),
    }
}
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "bounded socket address and filesystem identity"
)]
impl Endpoint {
    #[expect(
        clippy::disallowed_types,
        reason = "one validated endpoint per host in the device snapshot"
    )]
    pub fn from_record(data: lodestone_json::Value<'_>) -> Option<Self> {
        let path = std::path::PathBuf::from(data.text("path"));
        let cwd = std::path::PathBuf::from(data.text("cwd"));
        if !cwd.is_absolute() || path.parent()? != cwd.join(".roost") {
            return None;
        }
        Some(Self {
            cwd,
            lane: lane(path.file_name()?.to_str()?).ok()?,
            stamp: data.text("stamp"),
        })
    }

    pub fn local(path: &Path) -> io::Result<Self> {
        let file = path.file_name().and_then(|v| v.to_str()).unwrap_or("");
        Ok(Self {
            cwd: env::current_dir()?,
            lane: lane(file)?,
            stamp: Self::stamp(path)?,
        })
    }
    pub fn stamp(path: &Path) -> io::Result<String> {
        let s = path.symlink_metadata()?;
        if !s.file_type().is_socket() {
            return Err(io::Error::other("expected host socket"));
        }
        Ok(Self::generation(&s))
    }
    pub fn generation(s: &std::fs::Metadata) -> String {
        let ns = i128::from(s.ctime()) * 1_000_000_000 + i128::from(s.ctime_nsec());
        format!("{}:{}:{ns}", s.dev(), s.ino())
    }
    pub fn path(&self) -> PathBuf {
        let base = if env::current_dir().is_ok_and(|d| d == self.cwd) {
            Path::new("")
        } else {
            &self.cwd
        };
        base.join(".roost").join(self.lane)
    }
    pub fn connect(&self) -> io::Result<UnixStream> {
        let path = self.path();
        if Self::stamp(&path)? != self.stamp {
            return Err(io::Error::other("Host changed. Reopen the device list."));
        }
        let mut s = dial(&path)?;
        if Self::stamp(&path)? != self.stamp {
            return Err(io::Error::other("Host changed. Reopen the device list."));
        }
        s.set_read_timeout(Some(Duration::from_secs(10)))?;
        s.set_write_timeout(Some(Duration::from_secs(5)))?;
        if self.lane != "demo.sock" {
            let caps = crate::wire::request(&mut s, "capabilities", 0, "")?;
            crate::launch::verify_identity(&mut s, &caps)?;
        }
        Ok(s)
    }
}

// A deep project path may exceed sockaddr_un even for two neighbouring
// projects. Only shorten the address passed to connect. Never change cwd.
pub fn dial(path: &Path) -> io::Result<UnixStream> {
    UnixStream::connect(short(path)?)
}
#[expect(
    clippy::disallowed_types,
    reason = "one short equivalent address for a long project socket"
)]
pub(crate) fn short(path: &Path) -> io::Result<PathBuf> {
    short_from(path, &env::current_dir()?)
}
#[expect(
    clippy::disallowed_types,
    reason = "preflight the same socket from a different directory"
)]
pub(crate) fn short_from(path: &Path, cwd: &Path) -> io::Result<PathBuf> {
    if path.is_absolute() && path.as_os_str().len() > 103 {
        let mut base = cwd;
        let mut short = Path::new("").to_path_buf();
        while !path.starts_with(base) {
            base = base
                .parent()
                .ok_or_else(|| io::Error::other("unrelated socket path"))?;
            short.push("..");
        }
        short.push(path.strip_prefix(base).map_err(io::Error::other)?);
        return Ok(short);
    }
    Ok(path.to_path_buf())
}
