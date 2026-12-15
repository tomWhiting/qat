//! Synthetic E11. The trusted host owns setup and policy. The only
//! service-facing invocations are open/head and a declared focus name.
#![forbid(unsafe_code)]

mod store;

use haematite::{Database, Hash, ReadOnlyDatabase};
use std::{
    fs::{File, OpenOptions},
    io::{Read, Write},
    os::unix::fs::OpenOptionsExt,
    path::Path,
    process::ExitCode,
};
use store::Result;

// The two walks deliberately reuse the same local IDs and source bytes.
// An occurrence derives its identity from its key, not its contents.
const STEP: &[u8] = b"walk 1 step 2 source sentence abc";
const SAVED: &[u8] = b"saved-root";
const CROSS: &[u8] = b"tools/save-1 philosophy/save-1";
const FIXTURE: &[u8] = b"tools/save-1 evidence/save-1";

#[derive(Clone, Copy)]
enum Focus {
    Philosophy,
    Tools,
}

impl Focus {
    fn parse(s: &str) -> Result<Self> {
        match s {
            "philosophy" => Ok(Self::Philosophy),
            "tools" => Ok(Self::Tools),
            _ => Err("unknown focus".into()),
        }
    }

    const fn name(self) -> &'static str {
        match self {
            Self::Philosophy => "philosophy",
            Self::Tools => "tools",
        }
    }

    fn occurrence(self, save: u8) -> Vec<u8> {
        format!("{}/save-{save}", self.name()).into_bytes()
    }
}

// The policy inode never changes. A station can take the same shared
// flock across process launch and exchange delivery. No grants travel
// with a saved root, a request or a projection.
fn permit(dir: &Path, policy: &str) -> Result<()> {
    let value = match policy {
        "both" => b'B',
        "philosophy" => b'P',
        "tools" => b'T',
        "neither" => b'N',
        "no-link" => b'L',
        _ => return Err("unknown policy".into()),
    };
    let mut file = OpenOptions::new()
        .write(true)
        .open(dir.join("permission"))?;
    file.lock()?;
    file.write_all(&[value])?;
    file.sync_all()?;
    Ok(())
}

fn seed(dir: &Path, linked: bool) -> Result<()> {
    let db = store::create(dir, "focus")?;
    let written = (|| -> Result<()> {
        for name in ["philosophy/save-1", "tools/save-1", "evidence/save-1"] {
            db.put(name.as_bytes().to_vec(), STEP.to_vec())?;
        }
        if linked {
            db.put(b"obstruction".to_vec(), CROSS.to_vec())?;
        }
        db.put(b"fixture".to_vec(), FIXTURE.to_vec())?;
        let roots = db.commit()?;
        let saved = roots.get(&0).ok_or("missing root")?;
        db.put(SAVED.to_vec(), saved.as_bytes().to_vec())?;
        db.commit()?;
        Ok(())
    })();
    db.close()?;
    written?;
    OpenOptions::new()
        .write(true)
        .mode(0o600)
        .create_new(true)
        .open(dir.join("permission"))?;
    permit(dir, "both")
}

fn advance(dir: &Path, focus: Focus) -> Result<()> {
    let db = Database::open(dir.join("focus"), store::runtime())?;
    let added = (|| -> Result<()> {
        let key = focus.occurrence(3);
        if db.get(&focus.occurrence(1))?.as_deref() != Some(STEP) || db.get(&key)?.is_some() {
            return Err("wrong predecessor".into());
        }
        db.put(key, STEP.to_vec())?;
        db.commit()?;
        Ok(())
    })();
    db.close()?;
    added
}

struct Pending<'a> {
    dir: &'a Path,
    db: ReadOnlyDatabase,
    root: Hash,
    focus: Focus,
}

impl<'a> Pending<'a> {
    fn prepare(dir: &'a Path, focus: Focus, head: bool) -> Result<Self> {
        let db = ReadOnlyDatabase::open(dir.join("focus"))?;
        if db.shard_count() != 1 {
            return Err("unexpected shards".into());
        }
        let snapshot = db.snapshot()?;
        let current = snapshot
            .first()
            .ok_or("missing shard")?
            .committed_root()
            .ok_or("missing root")?;
        let root = if head {
            current
        } else {
            let pin = db.get_at(0, current, SAVED)?.ok_or("missing basis")?;
            Hash::from_bytes(pin.as_slice().try_into()?)
        };
        Ok(Self {
            dir,
            db,
            root,
            focus,
        })
    }

    fn present(&self, key: &[u8], expected: &[u8]) -> Result<bool> {
        match self.db.get_at(0, self.root, key)? {
            Some(value) if value == expected => Ok(true),
            Some(_) => Err("unexpected evidence".into()),
            None => Ok(false),
        }
    }

    fn deliver(&self, mut out: impl Write) -> Result<()> {
        let mut grant = File::open(self.dir.join("permission"))?;
        grant.try_lock_shared()?;
        let mut policy = [0; 1];
        grant.read_exact(&mut policy)?;
        if grant.read(&mut [0])? != 0 {
            return Err("bad policy".into());
        }
        let cross = match (policy[0], self.focus) {
            (b'B', _) => true,
            (b'L', _) | (b'P', Focus::Philosophy) | (b'T', Focus::Tools) => false,
            _ => return Err("restricted".into()),
        };
        if !self.present(&self.focus.occurrence(1), STEP)? {
            return Err("missing occurrence".into());
        }
        let save = if self.present(&self.focus.occurrence(3), STEP)? {
            3
        } else {
            1
        };
        let mut links = Vec::with_capacity(2);
        // A relationship names save 1 on both ends, even after a move.
        if save == 1 {
            if cross && self.present(b"obstruction", CROSS)? {
                let peer = match self.focus {
                    Focus::Philosophy => Focus::Tools,
                    Focus::Tools => Focus::Philosophy,
                };
                if self.present(&peer.occurrence(1), STEP)? {
                    links.push(format!("link obstruction {} save-1\n", peer.name()));
                }
            }
            if matches!(self.focus, Focus::Tools)
                && self.present(b"fixture", FIXTURE)?
                && self.present(b"evidence/save-1", STEP)?
            {
                links.push("link fixture evidence save-1\n".to_owned());
            }
        }
        let reply = format!(
            "focus {}\nstep walk 2 save-{save}\nlinks {}\n{}",
            self.focus.name(),
            links.len(),
            links.concat()
        );
        out.write_all(reply.as_bytes())?;
        out.flush()?;
        Ok(())
    }
}

fn run() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let path = args.next().ok_or("missing directory")?;
    let dir = Path::new(&path);
    let verb = args.next().ok_or("missing verb")?;
    let arg = args.next();
    if args.next().is_some() {
        return Err("extra argument".into());
    }
    let value = arg
        .as_ref()
        .map(|s| s.to_str().ok_or("invalid argument"))
        .transpose()?;
    match (verb.to_str(), value) {
        (Some("seed"), None) => seed(dir, true),
        (Some("seed"), Some("unlinked")) => seed(dir, false),
        (Some("advance-philosophy"), None) => advance(dir, Focus::Philosophy),
        (Some("advance-tools"), None) => advance(dir, Focus::Tools),
        (Some("permit"), Some(policy)) => permit(dir, policy),
        (Some("head" | "open"), Some(name)) => {
            Pending::prepare(dir, Focus::parse(name)?, verb == "head")?
                .deliver(std::io::stdout().lock())
        }
        _ => Err("unknown command".into()),
    }
}

fn main() -> ExitCode {
    if run().is_ok() {
        ExitCode::SUCCESS
    } else {
        eprintln!("focus unavailable");
        ExitCode::FAILURE
    }
}

#[test]
fn revoke_after_snapshot_before_delivery() -> Result<()> {
    struct Reply {
        bytes: Vec<u8>,
        writer: File,
        flushed: bool,
    }

    impl Write for Reply {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.bytes.write(bytes)
        }

        fn flush(&mut self) -> std::io::Result<()> {
            assert!(matches!(
                self.writer.try_lock(),
                Err(std::fs::TryLockError::WouldBlock)
            ));
            self.flushed = true;
            Ok(())
        }
    }

    // Cargo may reuse the test binary after the previous workspace was removed.
    // Each invocation supplies its own disposable directory at run time.
    let workspace = std::env::var_os("CARGO_MANIFEST_DIR").ok_or("missing trial workspace")?;
    let dir = Path::new(&workspace).join("pending");
    seed(&dir, true)?;
    let tools = Pending::prepare(&dir, Focus::Tools, false)?;
    let philosophy = Pending::prepare(&dir, Focus::Philosophy, true)?;
    // Keep the original projection private. Render from the pinned
    // snapshot again on delivery, even on the same reader.
    let mut held = Vec::new();
    tools.deliver(&mut held)?;
    assert_eq!(
        held,
        b"focus tools\nstep walk 2 save-1\nlinks 2\nlink obstruction philosophy save-1\nlink fixture evidence save-1\n"
    );
    permit(&dir, "tools")?;
    let mut visible = Reply {
        bytes: Vec::new(),
        writer: OpenOptions::new()
            .write(true)
            .open(dir.join("permission"))?,
        flushed: false,
    };
    tools.deliver(&mut visible)?;
    assert!(visible.flushed);
    visible.writer.try_lock()?;
    visible.writer.unlock()?;
    assert_eq!(
        visible.bytes,
        b"focus tools\nstep walk 2 save-1\nlinks 1\nlink fixture evidence save-1\n"
    );
    let mut hidden = Vec::new();
    assert!(philosophy.deliver(&mut hidden).is_err());
    assert_eq!(hidden, b"");
    Ok(())
}
