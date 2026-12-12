//! Select exact source values from one immutable JSON file or bounded stdin.
//! Arguments describe typed steps. This example has no expression parser.
use lodestone_json::{DEPTH, Selector, Step};
use std::{
    env,
    fs::File,
    io::{self, Cursor, Read, Seek, SeekFrom, Write},
    ops::Range,
    process::ExitCode,
};

const MAX_RESULTS: usize = 4096;
const MAX_PIPE: u64 = 1 << 20;

fn step(arg: &str) -> io::Result<Step<'_>> {
    if let Some(key) = arg.strip_prefix("key:") {
        return Ok(Step::Key(key));
    }
    if let Some(index) = arg.strip_prefix("index:") {
        return index.parse().map(Step::Index).map_err(io::Error::other);
    }
    if arg == "each" {
        return Ok(Step::Each);
    }
    Err(io::Error::other("expected key:NAME, index:N or each"))
}

fn select(input: &mut impl Read, path: &[Step<'_>]) -> io::Result<Vec<Range<u64>>> {
    let error = |e| io::Error::other(format!("{e:?}"));
    let mut selector = Selector::new(path, MAX_RESULTS).map_err(error)?;
    let mut buf = [0; 16384];
    loop {
        match input.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => selector.feed(&buf[..n]).map_err(error)?,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => (),
            Err(e) => return Err(e),
        }
    }
    selector.finish().map_err(error)
}

fn replay(
    input: &mut (impl Read + Seek),
    hits: &[Range<u64>],
    out: &mut impl Write,
) -> io::Result<()> {
    for span in hits {
        input.seek(SeekFrom::Start(span.start))?;
        let n = span.end - span.start;
        write!(out, "{span:?}\t")?;
        if io::copy(&mut input.take(n), out)? != n {
            return Err(io::Error::other("short replay"));
        }
        writeln!(out)?;
    }
    out.flush()
}

fn run() -> io::Result<()> {
    let mut args = env::args_os().skip(1);
    let file = args
        .next()
        .ok_or_else(|| io::Error::other("usage: select FILE|- [key:NAME|index:N|each] ..."))?;
    let args: Vec<_> = args.take(DEPTH + 1).collect();
    let path: Vec<_> = args
        .iter()
        .map(|a| {
            step(
                a.to_str()
                    .ok_or_else(|| io::Error::other("expected UTF-8 step"))?,
            )
        })
        .collect::<io::Result<_>>()?;
    if path.len() > DEPTH {
        return Err(io::Error::other("path too deep"));
    }
    let mut out = io::stdout().lock();
    if file == "-" {
        let mut bytes = Vec::new();
        io::stdin()
            .lock()
            .take(MAX_PIPE + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_PIPE {
            return Err(io::Error::other("stdin exceeds 1 MiB"));
        }
        let mut input = Cursor::new(bytes);
        let hits = select(&mut input, &path)?;
        replay(&mut input, &hits, &mut out)
    } else {
        let mut input = File::open(file)?;
        let before = input.metadata()?;
        if !before.is_file() {
            return Err(io::Error::other("expected regular file or -"));
        }
        let hits = select(&mut input, &path)?;
        let after = input.metadata()?;
        if before.len() != after.len() || before.modified()? != after.modified()? {
            return Err(io::Error::other("file changed"));
        }
        replay(&mut input, &hits, &mut out)
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("select: {e}");
            ExitCode::from(2)
        }
    }
}
