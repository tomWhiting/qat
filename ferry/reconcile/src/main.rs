//! `ferry-reconcile <facts dir> [--out <path>]`
//!
//! Reads `facts.json` and `spec.json` from the directory and writes the
//! reconciled value as JSON with a final newline.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use ferry_rt::Json;

const USAGE: &str = "usage: ferry-reconcile <facts dir> [--out <path>]";

struct Arguments {
    facts: PathBuf,
    out: Option<PathBuf>,
}

fn arguments() -> Result<Arguments, String> {
    let mut facts = None;
    let mut out = None;
    let mut rest = std::env::args_os().skip(1);
    while let Some(argument) = rest.next() {
        if argument == "--out" {
            let path = rest
                .next()
                .ok_or_else(|| format!("--out needs a path\n{USAGE}"))?;
            out = Some(PathBuf::from(path));
        } else if facts.is_none() {
            facts = Some(PathBuf::from(argument));
        } else {
            return Err(format!(
                "unexpected argument {}\n{USAGE}",
                argument.to_string_lossy()
            ));
        }
    }
    Ok(Arguments {
        facts: facts.ok_or(USAGE)?,
        out,
    })
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|error| format!("{}: {error}", path.display()))
}

fn member<'a>(facts: &'a Json, name: &str, path: &Path) -> Result<&'a Json, String> {
    facts
        .get(name)
        .ok_or_else(|| format!("{}: no member {name} at the top level", path.display()))
}

fn run() -> Result<(), String> {
    let arguments = arguments()?;
    let facts_path = arguments.facts.join("facts.json");
    let facts = Json::parse(&read(&facts_path)?).map_err(|error| {
        format!(
            "{}: {} at byte {}",
            facts_path.display(),
            error.message,
            error.offset
        )
    })?;
    let spec = read(&arguments.facts.join("spec.json"))?;
    let inventory = member(&facts, "inventory", &facts_path)?;
    let observations = member(&facts, "observations", &facts_path)?;
    let reconciled = ferry_reconcile::reconcile(&spec, inventory, observations)
        .map_err(|error| error.to_string())?;
    let mut bytes = reconciled.to_bytes();
    bytes.push(b'\n');
    match &arguments.out {
        Some(path) => {
            std::fs::write(path, bytes).map_err(|error| format!("{}: {error}", path.display()))
        }
        None => std::io::stdout()
            .lock()
            .write_all(&bytes)
            .map_err(|error| format!("standard output: {error}")),
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("ferry-reconcile: {message}");
            ExitCode::from(2)
        }
    }
}
