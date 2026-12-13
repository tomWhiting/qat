//! Run one filter on one JSON argument, writing original token spellings.
use lodestone_jq::{Limits, Query};
use lodestone_json::Value;
use std::{
    env,
    io::{self, Write},
    process::ExitCode,
};

fn run() -> Result<(), (u8, String)> {
    let mut args = env::args_os().skip(1);
    let usage = || (2, "usage: filter QUERY JSON".to_owned());
    let text = args.next().ok_or_else(usage)?;
    let query =
        Query::compile(text.to_str().ok_or_else(usage)?).map_err(|e| (3, format!("{e:?}")))?;
    let data = args.next().ok_or_else(usage)?;
    if args.next().is_some() {
        return Err(usage());
    }
    let value = Value::parse(data.as_encoded_bytes()).map_err(|e| (4, format!("{e:?}")))?;
    let mut out = io::stdout().lock();
    for result in query.run(value, Limits::default()) {
        let output = result.map_err(|e| (5, format!("{e:?}")))?;
        out.write_all(output.raw())
            .and_then(|()| writeln!(out))
            .map_err(|e| (1, e.to_string()))?;
    }
    out.flush().map_err(|e| (1, e.to_string()))
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err((code, message)) => {
            let _ = writeln!(io::stderr(), "{message}");
            ExitCode::from(code)
        }
    }
}
