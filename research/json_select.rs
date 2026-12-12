//! R39. One validated traversal vs matching while parsing, then repeated
//! access to the same path. The prior table projection guards the hot path.
use lodestone_json::{Scanner, Selector, Step, Value};
use std::{hint::black_box, mem::size_of, ops::Range, time::Instant};

type Hits = Vec<Range<u64>>;
const PATH: &[Step] = &[Step::Key("messages"), Step::Each, Step::Key("content")];

fn direct(root: Value<'_>) -> Hits {
    let mut out = Vec::new();
    for entry in root
        .children()
        .filter(|c| c.key.unwrap().equals_str("messages"))
    {
        for item in entry.value.children() {
            for field in item.value.children() {
                if field.key.is_some_and(|k| k.equals_str("content")) {
                    out.push(field.value.span());
                }
            }
        }
    }
    out
}

fn select(input: &[u8]) -> Hits {
    let mut s = Selector::new(PATH, 4096).unwrap();
    for chunk in input.chunks(16384) {
        s.feed(chunk).unwrap();
    }
    s.finish().unwrap()
}

macro_rules! projection {
    ($name:ident,$scanner:ty) => {
        fn $name(input: &[u8]) {
            let mut s = <$scanner>::new();
            let mut emit = |e| {
                black_box(e);
            };
            for chunk in input.chunks(16384) {
                s.feed(chunk, &mut emit).unwrap();
            }
            s.finish(&mut emit).unwrap();
        }
    };
}
projection!(before, prior::Scanner);
projection!(after, Scanner);

fn run(input: &[u8], kind: usize) {
    match kind {
        0 => before(input),
        1 => after(input),
        2 => {
            black_box(direct(Value::parse(input).unwrap()));
        }
        3 => {
            black_box(select(input));
        }
        4 => {
            let root = Value::parse(input).unwrap();
            for _ in 0..8 {
                black_box(direct(black_box(root)));
            }
        }
        5 => {
            for _ in 0..8 {
                black_box(select(black_box(input)));
            }
        }
        6 => {
            let hits = select(input);
            for _ in 0..8 {
                for span in black_box(&hits) {
                    black_box(span);
                }
            }
        }
        _ => unreachable!(),
    }
}

fn main() {
    println!(
        "scanner before {} after {} selector {} span {}",
        size_of::<prior::Scanner>(),
        size_of::<Scanner>(),
        size_of::<Selector>(),
        size_of::<Range<u64>>()
    );
    for (name, count, stride, padding) in [
        ("sparse", 2048, 128, 48),
        ("dense", 2048, 1, 48),
        ("giant", 1, 1, 1 << 20),
    ] {
        let mut text = String::from(r#"{"messages":["#);
        for i in 0..count {
            if i != 0 {
                text.push(',');
            }
            let key = if i % stride != 0 {
                "skipped"
            } else if i / stride % 2 == 0 {
                "content"
            } else {
                r"cont\u0065nt"
            };
            text.push_str(&format!(
                r#"{{"pad":"{}","{key}":{i}}}"#,
                "x".repeat(padding)
            ));
        }
        text.push_str("]}");
        let input = text.as_bytes();
        let a = direct(Value::parse(input).unwrap());
        let b = select(input);
        assert_eq!(a, b);
        assert_eq!(a.len(), count / stride);
        for (i, r) in a.iter().enumerate() {
            assert_eq!(
                &input[r.start as usize..r.end as usize],
                (i * stride).to_string().as_bytes()
            );
        }
        println!(
            "{name} {} bytes {} hits capacities {} {}",
            input.len(),
            a.len(),
            a.capacity(),
            b.capacity()
        );
        let mut times = [[0; 6]; 7];
        for k in 0..7 {
            run(input, k);
        }
        for i in 0..6 {
            for j in 0..7 {
                let k = if i % 2 == 0 { j } else { 6 - j };
                let start = Instant::now();
                run(black_box(input), k);
                times[k][i] = start.elapsed().as_micros();
            }
        }
        for (tag, mut t) in [
            "before", "after", "direct", "path", "walk8", "path8", "reuse8",
        ]
        .iter()
        .zip(times)
        {
            t.sort();
            println!("{tag} {} {} {}", t[0], (t[2] + t[3]) / 2, t[5]);
        }
    }
}
