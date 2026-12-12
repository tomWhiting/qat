//! R17. Do independent CSV/TSV block summaries repay their construction?
//!
//! Check all entry states, complete records and fields, source ranges and
//! first errors against a scalar grammar. Both associations of every pair
//! of cuts must match. Reject any divergence before measuring throughput.
//! Counters include only separators until one final EOF operation.
//!
//! Each indexed method retains one entry per 32 KiB block, including the
//! short tail. Production framing and the grammar retain no per-block data.
//! Compare resident input only. These timings cannot justify startup or
//! navigation claims, filesystem costs or speedups from parallel execution.

use std::hint::black_box;
use std::mem::size_of;
use std::time::Instant;

use qat_table::{Decoder, Dialect, End, Error, ErrorKind, Field, Scanner};

const BLOCK: usize = 32 * 1024;
const _: () = assert!(BLOCK <= u16::MAX as usize);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Start,
    Later,
    Bare,
    Quoted,
    Closed,
    Cr,
    Bad,
}

use State::{Bad, Bare, Closed, Cr, Later, Quoted, Start};
const STATES: [State; 7] = [Start, Later, Bare, Quoted, Closed, Cr, Bad];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Path {
    state: State,
    rows: u64,
    fields: u64,
}

type Map = [Path; 7];
type Total = (bool, u64, u64);

impl Path {
    const fn new(state: State) -> Self {
        Self {
            state,
            rows: 0,
            fields: 0,
        }
    }

    fn then(self, right: Self) -> Self {
        Self {
            state: right.state,
            rows: self.rows.checked_add(right.rows).expect("record count"),
            fields: self.fields.checked_add(right.fields).expect("field count"),
        }
    }

    fn finish(self) -> Total {
        let valid = !matches!(self.state, Bad | Cr | Quoted);
        let tail = u64::from(valid && self.state != Start);
        (
            valid,
            self.rows.checked_add(tail).expect("final record"),
            self.fields.checked_add(tail).expect("final field"),
        )
    }
}

fn compose(a: Map, b: Map) -> Map {
    a.map(|p| p.then(b[p.state as usize]))
}

// Columns are data, separator, double quote, CR and LF, as in R1.
const NEXT: [[State; 5]; 7] = [
    [Bare, Later, Quoted, Cr, Start],
    [Bare, Later, Quoted, Cr, Start],
    [Bare, Later, Bad, Cr, Start],
    [Quoted, Quoted, Closed, Quoted, Quoted],
    [Bad, Later, Quoted, Cr, Start],
    [Bad, Bad, Bad, Bad, Start],
    [Bad, Bad, Bad, Bad, Bad],
];

fn classes(dialect: Dialect) -> [u8; 256] {
    let mut table = [0; 256];
    table[dialect.separator() as usize] = 1;
    table[b'"' as usize] = 2;
    table[b'\r' as usize] = 3;
    table[b'\n' as usize] = 4;
    table
}

#[derive(Clone, Copy)]
struct Local {
    state: State,
    rows: u16,
    fields: u16,
}

impl Local {
    fn expand(self) -> Path {
        Path {
            state: self.state,
            rows: u64::from(self.rows),
            fields: u64::from(self.fields),
        }
    }
}

fn scan(bytes: &[u8], table: &[u8; 256], mut state: State) -> Local {
    assert!(bytes.len() <= BLOCK);
    let (mut rows, mut fields) = (0, 0);
    for &b in bytes {
        state = NEXT[state as usize][table[b as usize] as usize];
        if state == Bad {
            break;
        }
        // A byte can terminate at most one record and one field. Both
        // counters are bounded by the checked block length.
        rows += u16::from(state == Start);
        fields += u16::from(matches!(state, Start | Later));
    }
    Local {
        state,
        rows,
        fields,
    }
}

// Store counters separately to avoid padding every entry.
#[derive(Clone, Copy)]
struct Routes<const N: usize> {
    exit: [State; N],
    rows: [u16; N],
    fields: [u16; N],
}

impl<const N: usize> Routes<N> {
    fn build(bytes: &[u8], table: &[u8; 256], entries: [State; N]) -> Self {
        let routes = entries.map(|q| scan(bytes, table, q));
        Self {
            exit: routes.map(|p| p.state),
            rows: routes.map(|p| p.rows),
            fields: routes.map(|p| p.fields),
        }
    }

    fn get(self, i: usize) -> Path {
        Local {
            state: self.exit[i],
            rows: self.rows[i],
            fields: self.fields[i],
        }
        .expand()
    }
}

type Full = Routes<7>;

#[derive(Clone, Copy)]
struct Pair {
    routes: Routes<2>,
    first: Option<u8>,
}

impl Pair {
    fn build(bytes: &[u8], table: &[u8; 256]) -> Self {
        Self {
            routes: Routes::build(bytes, table, [Start, Quoted]),
            first: bytes.first().map(|&b| table[b as usize]),
        }
    }

    fn apply(self, entry: State) -> Path {
        let Some(first) = self.first else {
            return Path::new(entry);
        };
        // Inspect each column of NEXT. Every entry except Quoted either
        // fails immediately or agrees with Start on the first byte. Equal
        // states then count identical separators throughout the suffix.
        if NEXT[entry as usize][first as usize] == Bad {
            return Path::new(Bad);
        }
        self.routes.get(usize::from(entry == Quoted))
    }

    fn expand(self) -> Map {
        STATES.map(|q| self.apply(q))
    }
}

// Independent scalar grammar. Parse one whole field, then its separator.
// No use of NEXT, block summaries, scanner state or incremental field logic.
// Return the pre-EOF state and emit a final pending field only at true EOF.
fn grammar(bytes: &[u8], dialect: Dialect, mut emit: impl FnMut(Field)) -> (Path, Option<Error>) {
    let sep = match dialect {
        Dialect::Csv => b',',
        Dialect::Tsv => b'\t',
    };
    let error = |kind, at: usize| {
        Some(Error {
            offset: at as u64,
            kind,
        })
    };
    let mut path = Path::new(Start);
    let mut i = 0;
    while i < bytes.len() {
        let start = i as u64;
        let quoted = bytes[i] == b'"';
        if quoted {
            i += 1;
            loop {
                while i < bytes.len() && bytes[i] != b'"' {
                    i += 1;
                }
                if i == bytes.len() {
                    path.state = Quoted;
                    return (path, error(ErrorKind::Unterminated, i));
                }
                i += 1;
                if bytes.get(i) != Some(&b'"') {
                    break;
                }
                i += 1;
            }
        } else {
            while i < bytes.len() && bytes[i] != sep && !matches!(bytes[i], b'\r' | b'\n') {
                if bytes[i] == b'"' {
                    path.state = Bad;
                    return (path, error(ErrorKind::QuoteInBareField, i));
                }
                i += 1;
            }
        }
        let span = start..i as u64;
        let (end, width) = match bytes.get(i) {
            None => {
                path.state = if quoted { Closed } else { Bare };
                emit(Field {
                    span,
                    quoted,
                    end: End::Eof,
                });
                return (path, None);
            }
            Some(&b) if b == sep => (End::Delimiter, 1),
            Some(b'\n') => (End::Lf, 1),
            Some(b'\r') if bytes.get(i + 1) == Some(&b'\n') => (End::CrLf, 2),
            Some(b'\r') => {
                path.state = if i + 1 == bytes.len() { Cr } else { Bad };
                return (path, error(ErrorKind::BareCr, i));
            }
            _ => {
                path.state = Bad;
                return (path, error(ErrorKind::AfterQuote, i));
            }
        };
        emit(Field { span, quoted, end });
        i += width;
        path.fields += 1;
        if end == End::Delimiter {
            path.state = Later;
        } else {
            path.state = Start;
            path.rows += 1;
        }
    }
    if path.state == Later {
        emit(Field {
            span: i as u64..i as u64,
            quoted: false,
            end: End::Eof,
        });
    }
    (path, None)
}

fn streaming<'a>(
    chunks: impl Iterator<Item = &'a [u8]>,
    dialect: Dialect,
    mut emit: impl FnMut(Field),
) -> Result<(), Error> {
    let mut scanner = Scanner::new(dialect);
    for mut chunk in chunks {
        while let Some(field) = scanner.next(&mut chunk)? {
            emit(field);
        }
    }
    if let Some(field) = scanner.finish()? {
        emit(field);
    }
    Ok(())
}

fn check_trace<'a>(
    chunks: impl Iterator<Item = &'a [u8]>,
    dialect: Dialect,
    expected: &[Field],
    error: Option<Error>,
) {
    let mut fields = expected.iter();
    let got = streaming(chunks, dialect, |field| {
        assert_eq!(fields.next(), Some(&field))
    });
    assert_eq!(got.err(), error);
    assert_eq!(fields.next(), None);
}

fn check_small(input: &[u8], dialect: Dialect, table: &[u8; 256]) -> (usize, usize) {
    let mut expected = Vec::new();
    let (reference, error) = grammar(input, dialect, |field| expected.push(field));
    let direct = Full::build(input, table, STATES);
    let all = STATES.map(|q| direct.get(q as usize));
    assert_eq!(all[Start as usize], reference);
    // Reach each possible entry with a minimal real prefix. Only the Later
    // prefix has already completed a field. None completes a record.
    let sep = [dialect.separator()];
    let prefixes: [&[u8]; 7] = [b"", &sep, b"a", b"\"", b"\"\"", b"\r", b"a\""];
    for (state, prefix) in STATES.into_iter().zip(prefixes) {
        let mut seeded = grammar(&[prefix, input].concat(), dialect, drop).0;
        seeded.fields -= u64::from(state == Later);
        assert_eq!(
            all[state as usize], seeded,
            "entry {state:?} bytes {input:?}"
        );
    }
    let records = expected.iter().filter(|field| field.last()).count();
    assert_eq!(
        reference.finish(),
        (error.is_none(), records as u64, expected.len() as u64)
    );
    let summary = |bytes| Pair::build(bytes, table).expand();
    assert_eq!(summary(input), all);
    let mut cuts = 0;
    for i in 0..=input.len() {
        let left = summary(&input[..i]);
        for j in i..=input.len() {
            let mid = summary(&input[i..j]);
            let right = summary(&input[j..]);
            assert_eq!(compose(compose(left, mid), right), all);
            assert_eq!(compose(left, compose(mid, right)), all);
            check_trace(
                [&input[..i], &input[i..j], &input[j..]].into_iter(),
                dialect,
                &expected,
                error,
            );
            cuts += 1;
        }
    }
    (usize::from(error.is_none()), cuts)
}

fn check() {
    for dialect in [Dialect::Csv, Dialect::Tsv] {
        let table = classes(dialect);
        let alphabet = [b'a', dialect.separator(), b'"', b'\r', b'\n'];
        let (mut inputs, mut valid, mut cuts) = (0, 0, 0);
        for len in 0..=6 {
            for mut code in 0..5usize.pow(len) {
                let mut input = [0; 6];
                let slice = &mut input[..len as usize];
                for byte in &mut *slice {
                    *byte = alphabet[code % 5];
                    code /= 5;
                }
                let (ok, split) = check_small(slice, dialect, &table);
                inputs += 1;
                valid += ok;
                cuts += split;
            }
        }
        assert_eq!((inputs, valid, cuts), (19531, 3570, 513916));
        println!("{dialect:?} exhaustive inputs={inputs} valid={valid} cuts={cuts}");
        for input in [
            &b"\xff,\"a\r\nb\"\"c\",e\r\nx,y,z"[..],
            b"a\t\"x\ty\"\t\r\n\t",
            "🌏,\"é\"\"\u{0000}\"\r\n".as_bytes(),
            b"\"x\r\ny\"z\nok\n",
            b"\r\n\"\"\r",
        ] {
            check_small(input, dialect, &table);
        }
        check_large(dialect, &table);
    }
}

fn check_large(dialect: Dialect, table: &[u8; 256]) {
    let sep = dialect.separator();
    let mut opaque = vec![b'"'];
    for b in 0..=255 {
        opaque.push(b);
        if b == b'"' {
            opaque.push(b);
        }
    }
    opaque.extend_from_slice(b"\"\r\n");
    let mut giant = vec![b'"'];
    giant.resize(BLOCK - 1, b'a');
    giant.extend_from_slice(b"\"\"\r\n");
    giant.resize(2 * BLOCK - 2, b'b');
    giant.extend_from_slice(b"\"\r\n");
    giant.extend_from_slice(&[sep, sep, b'"', b'"', b'\n']);
    for bytes in [
        opaque,
        giant,
        vec![b'\n'; BLOCK],
        vec![sep; BLOCK],
        vec![b'"'; 2 * BLOCK + 1],
    ] {
        let mut fields = Vec::new();
        let (expected, error) = grammar(&bytes, dialect, |f| fields.push(f));
        for width in [1, 2, 3, 31, BLOCK / 2, BLOCK - 1, BLOCK] {
            check_trace(bytes.chunks(width), dialect, &fields, error);
            let map = bytes.chunks(width).fold(STATES.map(Path::new), |a, block| {
                compose(a, Pair::build(block, table).expand())
            });
            assert_eq!(map[0], expected);
        }
    }
}

// Methods all return the same validity and settled counts. The production
// scanner additionally constructs every source range. Indexed methods write
// a preallocated entry per block and resolve one result in source order.
#[derive(Clone, Copy, Debug)]
enum Method {
    Grammar,
    Scanner,
    Known,
    Seven,
    Two,
}

const METHODS: [Method; 5] = [
    Method::Grammar,
    Method::Scanner,
    Method::Known,
    Method::Seven,
    Method::Two,
];

struct Cache {
    known: Vec<Local>,
    seven: Vec<Full>,
    two: Vec<Pair>,
}

impl Cache {
    fn new(n: usize) -> Self {
        Self {
            known: Vec::with_capacity(n),
            seven: Vec::with_capacity(n),
            two: Vec::with_capacity(n),
        }
    }

    fn run(&mut self, bytes: &[u8], dialect: Dialect, method: Method) -> Total {
        let table = classes(dialect);
        let mut path = Path::new(Start);
        let blocks = bytes.chunks(BLOCK);
        match method {
            Method::Grammar => return grammar(bytes, dialect, drop).0.finish(),
            Method::Scanner => {
                let (mut rows, mut fields) = (0, 0);
                let result = streaming(blocks, dialect, |f| {
                    fields += 1;
                    rows += u64::from(f.last());
                });
                return (result.is_ok(), rows, fields);
            }
            Method::Known => {
                self.known.clear();
                for block in blocks {
                    let item = scan(block, &table, path.state);
                    path = path.then(item.expand());
                    self.known.push(item);
                }
                black_box(&self.known);
            }
            Method::Seven => {
                self.seven.clear();
                for block in blocks {
                    let item = Full::build(block, &table, STATES);
                    path = path.then(item.get(path.state as usize));
                    self.seven.push(item);
                }
                black_box(&self.seven);
            }
            Method::Two => {
                self.two.clear();
                for block in blocks {
                    let item = Pair::build(block, &table);
                    path = path.then(item.apply(path.state));
                    self.two.push(item);
                }
                black_box(&self.two);
            }
        }
        path.finish()
    }
}

fn measure(name: &str, bytes: &[u8], dialect: Dialect, rounds: usize) {
    let mut cache = Cache::new(bytes.len().div_ceil(BLOCK));
    let expected = cache.run(bytes, dialect, Method::Grammar);
    println!(
        "input {name} {dialect:?} bytes={} valid={} records={} fields={}",
        bytes.len(),
        expected.0,
        expected.1,
        expected.2
    );
    let mut times = METHODS.map(|_| Vec::with_capacity(rounds));
    for method in METHODS {
        assert_eq!(cache.run(bytes, dialect, method), expected, "{method:?}");
    }
    for r in 0..rounds {
        for i in 0..METHODS.len() {
            let k = (r + i) % METHODS.len();
            let start = Instant::now();
            let total = cache.run(black_box(bytes), dialect, METHODS[k]);
            let ns = start.elapsed().as_nanos();
            assert_eq!(total, expected);
            times[k].push(ns);
        }
    }
    for (method, mut samples) in METHODS.into_iter().zip(times) {
        println!("ns {name} {method:?} {samples:?}");
        samples.sort_unstable();
        let median = (samples[(rounds - 1) / 2] + samples[rounds / 2]) as f64 / 2.0;
        let n = bytes.len() as f64;
        println!(
            "ns/byte {name} {method:?} median={:.3} min={:.3} max={:.3}",
            median / n,
            samples[0] as f64 / n,
            samples[rounds - 1] as f64 / n
        );
    }
}

fn bench(rounds: usize) {
    assert!(rounds > 0);
    println!(
        "bytes scanner={} decoder={} field={} block={BLOCK} known={} seven={} two={} rounds={rounds}",
        size_of::<Scanner>(),
        size_of::<Decoder>(),
        size_of::<Field>(),
        size_of::<Local>(),
        size_of::<Full>(),
        size_of::<Pair>()
    );
    let target = 4 * 1024 * 1024;
    let repeat = |row: &[u8]| row.repeat(target / row.len());
    measure("narrow", &repeat(b"a,b,c,d,e\n"), Dialect::Csv, rounds);
    measure(
        "quoted",
        &repeat(b"001,\"x,y\",\"a\r\nb\"\"c\",,z\r\n"),
        Dialect::Csv,
        rounds,
    );
    let mut tsv = repeat("12\t\"München\t🌏\"\t123456789\tdata\n".as_bytes());
    tsv.extend_from_slice(b"\tend\t");
    measure("tsv", &tsv, Dialect::Tsv, rounds);
    let mut wide = vec![b'"'];
    wide.resize(target - 2, b'x');
    wide.extend_from_slice(b"\"\n");
    measure("wide", &wide, Dialect::Csv, rounds);
    let mut bad = repeat(b"alpha,beta,gamma\n");
    bad.extend_from_slice(b"\"done\"x\n");
    measure("bad", &bad, Dialect::Csv, rounds);
}

fn main() {
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        None | Some("check") => check(),
        Some("bench") => bench(args.next().map_or(10, |s| s.parse().expect("rounds"))),
        _ => panic!("usage: records [check|bench [rounds]]"),
    }
}
