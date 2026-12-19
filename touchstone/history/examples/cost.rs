//! Workload for research/cost.py. Only run on its disposable fixtures.
use std::fs;
use std::io;
use std::path::Path;
use std::time::Instant;
use touchstone_history::{History, Pin};

fn timed<T>(label: &str, f: impl FnOnce() -> io::Result<T>) -> io::Result<T> {
    let start = Instant::now();
    let result = f()?;
    println!("{label} {}", start.elapsed().as_micros());
    Ok(result)
}

fn main() -> io::Result<()> {
    let cwd = std::env::current_dir()?;
    let target = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../target")
        .canonicalize()?;
    if cwd.parent() != Some(&target)
        || !cwd
            .file_name()
            .is_some_and(|name| name.to_string_lossy().starts_with("history-cost-"))
    {
        return Err(io::Error::other(
            "run history/research/cost.py in Touchstone",
        ));
    }
    let root = Path::new("repo");
    let mode = std::env::args().nth(1).expect("mode");
    if mode == "init" {
        return History::create(root).map(drop);
    }
    if mode == "idle" {
        let _history = History::open(root)?;
        println!("ready");
        io::stdin().read_line(&mut String::new())?;
        return Ok(());
    }
    let path = "2026/01/01/000000.md";
    let file = root.join(path);
    let mut recorder = if mode == "on" {
        let history = History::open(root)?;
        let pin = Pin {
            revision: history.tip("main")?,
            path: path.into(),
        };
        assert_eq!(history.read(&pin.source())?, "original\n");
        Some((history, pin))
    } else {
        assert_eq!(mode, "off");
        None
    };
    for n in 0..5 {
        let body = format!("{n:04095}\n");
        timed("save", || {
            fs::write("draft", &body)?;
            fs::rename("draft", &file)?;
            if let Some((history, pin)) = &mut recorder {
                *pin = history.capture("main", &pin.source())?;
            }
            Ok(())
        })?;
        assert_eq!(fs::read_to_string(&file)?, body);
        if let Some((history, pin)) = &recorder {
            let found = timed("read", || history.read(&pin.source()))?;
            assert_eq!(found, body);
            let worker = format!("worker-{n}");
            timed("fork", || history.fork(&worker, &pin.revision))?;
            assert_eq!(history.tip(&worker)?, pin.revision);
            let message = timed("message", || {
                history.message(&worker, &pin.revision, "2026/12/31/120000", &body)
            })?;
            assert_eq!(history.read(&message.source())?, body);
            assert!(!root.join(message.path).exists());
        }
    }
    Ok(())
}
