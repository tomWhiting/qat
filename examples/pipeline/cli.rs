//! Both command forms bind before requesting any record arguments.
use super::{
    binding::{self, Expression},
    host,
};
use lodestone_jq::Query;
use lodestone_pipeline::{Chain, Failure, Limits, Plan, Step};
use lodestone_regex::Regex;
use std::{
    ffi::OsString,
    io::{self, BufRead, Read, Write},
    num::NonZeroUsize,
};

type Problem = (u8, String);
type Record<'a> = Result<&'a [u8], host::Fault>;

pub fn execute(
    args: impl Iterator<Item = OsString>,
    out: impl Write,
    log: impl Write,
) -> Result<(), Problem> {
    with_source(args, out, log, || io::stdin().lock())
}

pub fn with_source<R: BufRead>(
    mut args: impl Iterator<Item = OsString>,
    mut out: impl Write,
    mut log: impl Write,
    open: impl FnOnce() -> R,
) -> Result<(), (u8, String)> {
    let usage = || {
        (
            2,
            "usage: pipeline [--jsonl] (FILTER REGEX LIMIT | --expr EXPRESSION) [JSON ...]"
                .to_owned(),
        )
    };
    let filter = args.next().ok_or_else(usage)?;
    let streaming = filter == "--jsonl";
    let filter = if streaming {
        args.next().ok_or_else(usage)?
    } else {
        filter
    };
    let invalid = |e: binding::Error| (3, format!("expression bytes {:?}: {:?}", e.span, e.kind));
    let expression = if filter == "--expr" {
        let raw = args.next().ok_or_else(usage)?;
        Some(Expression::parse(raw.as_encoded_bytes()).map_err(invalid)?)
    } else {
        None
    };
    let (query, regex, limit) = if let Some(expr) = &expression {
        expr.compile().map_err(invalid)?
    } else {
        let query = Query::compile(filter.to_str().ok_or_else(usage)?)
            .map_err(|e| (3, format!("{e:?}")))?;
        let pattern = args.next().ok_or_else(usage)?;
        let regex = Regex::new(pattern.as_encoded_bytes()).map_err(|e| (3, format!("{e:?}")))?;
        let limit = args
            .next()
            .and_then(|n| n.to_str()?.parse().ok())
            .ok_or_else(usage)?;
        (query, regex, limit)
    };
    if streaming && args.next().is_some() {
        return Err(usage());
    }
    let mut records = Vec::new();
    let plan = host::plan(&query, &regex, limit).map_err(|e| (3, format!("{e:?}")))?;
    plan.explain(|op| {
        let _ = writeln!(log, "{op:?}");
    });
    let mut total = Totals {
        limits: Limits {
            work: 1 << 16,
            outputs: 4096,
        },
        reads: 0,
        passed: [0; 4],
    };
    if streaming && limit != 0 {
        let mut reader = open();
        let mut record = Vec::new();
        // Host buffer lives for a complete record. Never carry a borrowed
        // jq value into the next refill. Readers can prefetch bytes, but
        // demand ends before pulling another logical record at the limit.
        let max = lodestone_jq::Limits::default().input_bytes;
        record
            .try_reserve_exact(max + 1)
            .map_err(|_| (6, "record storage unavailable".to_owned()))?;
        while read_record(&mut reader, &mut record, max)? {
            let left = limit - total.passed[3];
            let batch = host::plan(&query, &regex, left).map_err(|e| (3, format!("{e:?}")))?;
            let end = total.consume(&batch, &[Ok(&record)], expression.as_ref(), &mut out)?;
            out.flush().map_err(|e| (1, e.to_string()))?;
            if !matches!(end, Step::End) {
                return total.finish(&end, &mut out, &mut log);
            }
        }
        return total.finish(&Step::End, &mut out, &mut log);
    }
    if !streaming {
        records.extend(args.take(65));
    }
    if records.len() > 64 {
        return Err((2, "at most 64 JSON arguments".to_owned()));
    }
    let input = records
        .iter()
        .map(|r| Ok(r.as_encoded_bytes()))
        .collect::<Vec<_>>();
    let end = total.consume(&plan, &input, expression.as_ref(), &mut out)?;
    total.finish(&end, &mut out, &mut log)
}

fn read_record(
    reader: &mut impl BufRead,
    record: &mut Vec<u8>,
    max: usize,
) -> Result<bool, Problem> {
    record.clear();
    let read = reader
        .take((max + 1) as u64)
        .read_until(b'\n', record)
        .map_err(|e| (1, e.to_string()))?;
    if record.last() == Some(&b'\n') {
        record.pop();
    }
    Ok(read != 0)
}

// This host has exactly one limit, at the tail, and record-local stages.
// Carry the same physical caps and logical operator totals across records.
// Splitting arbitrary plans here would break limits between two stages.
struct Totals {
    limits: Limits,
    reads: usize,
    passed: [usize; 4],
}

impl Totals {
    fn consume<'a>(
        &mut self,
        plan: &Plan<impl Chain<Input = &'a [u8], Output = host::Hit, Error = host::Fault>>,
        input: &[Record<'a>],
        expression: Option<&Expression>,
        out: &mut impl Write,
    ) -> Result<Step<host::Hit>, Problem> {
        let mut run = plan.run(input, self.limits);
        loop {
            match run.pull(NonZeroUsize::MIN, || false).map_err(|mut e| {
                e.record += self.reads;
                (
                    if e.failure.is_incomplete(host::Fault::is_incomplete) {
                        6
                    } else {
                        5
                    },
                    match (expression, e.failure) {
                        (
                            Some(expr),
                            Failure::Host(host::Fault::Filter(lodestone_jq::Error::Type {
                                query,
                                ..
                            })),
                        ) => format!("expression bytes {:?}: {e:?}", expr.query_span(query)),
                        _ => format!("{e:?}"),
                    },
                )
            })? {
                Step::Output {
                    record,
                    ordinal,
                    value,
                } => writeln!(
                    out,
                    "{}.{ordinal} decoded={:?} source={:?}",
                    record + self.reads,
                    value.decoded,
                    value.source
                )
                .map_err(|e| (1, e.to_string()))?,
                Step::Yield => (),
                end => {
                    self.reads += run.reads();
                    self.limits = run.remaining();
                    for (passed, more) in self.passed.iter_mut().zip(run.passed()) {
                        *passed += more;
                    }
                    return Ok(end);
                }
            }
        }
    }

    fn finish(
        &self,
        end: &Step<host::Hit>,
        out: &mut impl Write,
        log: &mut impl Write,
    ) -> Result<(), Problem> {
        let _ = writeln!(log, "{end:?} reads={} passed={:?}", self.reads, self.passed);
        out.flush().map_err(|e| (1, e.to_string()))
    }
}
