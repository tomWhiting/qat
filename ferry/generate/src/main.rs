//! `ferry-generate <facts dir> --runtime <dir> --out <dir> --cases <dir>
//! (--reconciled <path> | --no-spec) [--drop-field <def.field>]
//! [--drop-variant <def=value>]`

use std::path::PathBuf;
use std::process::ExitCode;

use ferry_generate::{Error, Options, Spec, run};

const USAGE: &str = "usage: ferry-generate <facts dir> --runtime <dir> --out <dir> --cases <dir> (--reconciled <path> | --no-spec) [--drop-field <def.field>] [--drop-variant <def=value>]";

/// Lowering follows type references recursively; SDK types nest far deeper
/// than the default stack of a thread allows for.
const STACK_BYTES: usize = 256 << 20;

fn usage(message: &str) -> Error {
    Error::Usage(format!("{message}\n{USAGE}"))
}

fn options(args: &[String]) -> Result<Options, Error> {
    let mut facts: Option<PathBuf> = None;
    let mut runtime: Option<PathBuf> = None;
    let mut out: Option<PathBuf> = None;
    let mut cases: Option<PathBuf> = None;
    let mut reconciled: Option<PathBuf> = None;
    let mut no_spec = false;
    let mut drop_field: Option<String> = None;
    let mut drop_variant: Option<String> = None;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        let mut value = || {
            rest.next()
                .cloned()
                .ok_or_else(|| usage(&format!("{arg} needs a value")))
        };
        match arg.as_str() {
            "--runtime" => runtime = Some(value()?.into()),
            "--out" => out = Some(value()?.into()),
            "--cases" => cases = Some(value()?.into()),
            "--reconciled" => reconciled = Some(value()?.into()),
            "--no-spec" => no_spec = true,
            "--drop-field" => drop_field = Some(value()?),
            "--drop-variant" => drop_variant = Some(value()?),
            flag if flag.starts_with("--") => {
                return Err(usage(&format!("unknown option {flag}")));
            }
            _ if facts.is_none() => facts = Some(arg.into()),
            _ => return Err(usage(&format!("unexpected argument {arg}"))),
        }
    }
    let spec = match (reconciled, no_spec) {
        (Some(path), false) => Spec::Reconciled(path),
        (None, true) => Spec::None,
        (Some(_), true) => return Err(usage("give --reconciled or --no-spec, not both")),
        (None, false) => return Err(usage("give --reconciled <path> or --no-spec")),
    };
    let need = |value: Option<PathBuf>, name: &str| {
        value.ok_or_else(|| usage(&format!("{name} is required")))
    };
    Ok(Options {
        facts: need(facts, "the facts directory")?,
        runtime: need(runtime, "--runtime")?,
        out: need(out, "--out")?,
        cases: need(cases, "--cases")?,
        spec,
        drop_field,
        drop_variant,
    })
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let work = move || options(&args).and_then(|options| run(&options));
    let outcome = std::thread::Builder::new()
        .stack_size(STACK_BYTES)
        .spawn(work)
        .map_err(|error| format!("cannot start the worker thread: {error}"))
        .and_then(|worker| {
            worker
                .join()
                .map_err(|_| "the generator stopped unexpectedly".to_owned())
        });
    match outcome {
        Ok(Ok(summary)) => {
            println!("{summary}");
            ExitCode::SUCCESS
        }
        Ok(Err(error)) => {
            eprintln!("ferry-generate: {error}");
            ExitCode::from(2)
        }
        Err(message) => {
            eprintln!("ferry-generate: {message}");
            ExitCode::from(2)
        }
    }
}
