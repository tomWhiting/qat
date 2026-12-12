//! Search one complete command-line argument. Exit 1 on a miss, 2 on error.
use lodestone_regex::{Order, Progress, Regex};
use std::{env, process::ExitCode};

fn main() -> ExitCode {
    let mut args = env::args_os().skip(1);
    let (Some(pattern), Some(input), None) = (args.next(), args.next(), args.next()) else {
        eprintln!("usage: find PATTERN INPUT");
        return ExitCode::from(2);
    };
    let re = match Regex::new(pattern.as_encoded_bytes()) {
        Ok(re) => re,
        Err(e) => {
            eprintln!("{:?} at bytes {:?}", e.kind, e.span);
            return ExitCode::from(2);
        }
    };
    let mut cursor = re
        .scan(input.as_encoded_bytes(), Order::Forward)
        .with_budget(1_000_000);
    loop {
        match cursor.resume(4096) {
            Progress::Hit(span) => {
                println!("{span:?}");
                return ExitCode::SUCCESS;
            }
            Progress::Miss => return ExitCode::FAILURE,
            Progress::NeedInput => unreachable!("closed input"),
            Progress::Yield => (),
            Progress::Exhausted => {
                eprintln!("search budget exhausted");
                return ExitCode::from(2);
            }
        }
    }
}
