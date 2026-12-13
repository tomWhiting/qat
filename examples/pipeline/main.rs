//! One filter, one byte pattern and a semantic limit over JSON arguments.
mod host;
use lodestone_jq::Query;
use lodestone_pipeline::{Limits, Step};
use lodestone_regex::Regex;
use std::{
    env,
    io::{self, Write},
    num::NonZeroUsize,
    process::ExitCode,
};

fn execute() -> Result<(), (u8, String)> {
    let usage = || {
        (
            2,
            "usage: pipeline FILTER REGEX LIMIT [JSON ...]".to_owned(),
        )
    };
    let mut args = env::args_os().skip(1);
    let filter = args.next().ok_or_else(usage)?;
    let query =
        Query::compile(filter.to_str().ok_or_else(usage)?).map_err(|e| (3, format!("{e:?}")))?;
    let pattern = args.next().ok_or_else(usage)?;
    let regex = Regex::new(pattern.as_encoded_bytes()).map_err(|e| (3, format!("{e:?}")))?;
    let limit = args
        .next()
        .and_then(|n| n.to_str()?.parse().ok())
        .ok_or_else(usage)?;
    let mut records = Vec::new(); // Backing storage outlives the borrowed input port.
    let plan = host::plan(&query, &regex, limit).map_err(|e| (3, format!("{e:?}")))?;
    let mut log = io::stderr().lock();
    plan.explain(|op| {
        let _ = writeln!(log, "{op:?}");
    });
    records.extend(args.take(65));
    if records.len() > 64 {
        return Err((2, "at most 64 JSON arguments".to_owned()));
    }
    let input = records
        .iter()
        .map(|r| Ok(r.as_encoded_bytes()))
        .collect::<Vec<_>>();
    let mut run = plan.run(
        &input,
        Limits {
            work: 1 << 16,
            outputs: 4096,
        },
    );
    let mut out = io::stdout().lock();
    loop {
        match run.pull(NonZeroUsize::MIN, || false).map_err(|e| {
            (
                if e.failure.is_incomplete(host::Fault::is_incomplete) {
                    6
                } else {
                    5
                },
                format!("{e:?}"),
            )
        })? {
            Step::Output {
                record,
                ordinal,
                value,
            } => writeln!(
                out,
                "{record}.{ordinal} decoded={:?} source={:?}",
                value.decoded, value.source
            )
            .map_err(|e| (1, e.to_string()))?,
            Step::Yield => (),
            end => {
                let _ = writeln!(
                    log,
                    "{end:?} reads={} passed={:?}",
                    run.reads(),
                    run.passed()
                );
                return out.flush().map_err(|e| (1, e.to_string()));
            }
        }
    }
}

fn main() -> ExitCode {
    match execute() {
        Ok(()) => ExitCode::SUCCESS,
        Err((code, message)) => {
            let _ = writeln!(io::stderr(), "{message}");
            ExitCode::from(code)
        }
    }
}
