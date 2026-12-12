use super::*;
use std::hint::black_box;
#[cfg(not(heap_probe))]
use std::time::Instant;

const LEN: usize = 512 * 1024;
const CASES: &[(&str, usize)] = &[
    ("tiny", 3),
    ("miss", 1),
    ("miss", 2),
    ("miss", 8),
    ("miss", 64),
    ("miss", 512),
    ("miss", 4096),
    ("miss", WINDOW + 1),
    ("miss", 65536),
    ("first", 1),
    ("first", 8),
    ("early", 1),
    ("early", 8),
    ("early", 512),
    ("seam", 8),
    ("seam", 512),
    ("late", 8),
    ("late", 512),
    ("log-prefix", 10),
    ("log-common", 3),
    ("log-rare", 10),
    ("binary", 5),
    ("small-cuts", 8),
    ("strided", 3),
    ("strided", 8),
    ("periodic", 7),
    ("periodic", 127),
    ("dense", 4),
    ("dense", 64),
    ("dense", 512),
];

fn fixture<const REV: bool>(case: &str, m: usize) -> (Vec<u8>, Vec<u8>, usize) {
    let mut seed = 0xaac0_0188_bb88_64ad;
    let data = b"[INFO] req=54013 path=/src/lib.rs status=200 latency=20ms user=test\n";
    let len = if case == "tiny" { 31 } else { LEN };
    let mut h: Vec<_> = data.iter().copied().cycle().take(len).collect();
    let mut p = vec![0xff; m];
    let mut window = WINDOW;
    match case {
        "tiny" | "miss" => {}
        "first" | "early" | "late" | "seam" => {
            let distance = match case {
                "first" => 0,
                "early" => 2,
                "late" => len - m - 2,
                _ => WINDOW - m / 2,
            };
            let start = if REV { len - distance - m } else { distance };
            h[start..start + m].copy_from_slice(&p);
        }
        "log-prefix" => p.copy_from_slice(b"status=500"),
        "log-common" => p.copy_from_slice(b"s_s"),
        "log-rare" => p.copy_from_slice(b"FAILURE!!!"),
        "binary" => {
            for b in &mut h {
                *b = random(&mut seed);
            }
            p.copy_from_slice(&[0, 255, 0, 129, 0]);
        }
        "small-cuts" => window = 128,
        "strided" => {
            h.fill(b'-');
            for chunk in h.chunks_exact_mut(m) {
                chunk[0] = b'a';
                chunk[m - 1] = b'a';
            }
            p.copy_from_slice(&h[..m]);
            p[1] = b'_';
        }
        "periodic" => {
            for (i, b) in h.iter_mut().enumerate() {
                *b = (i % 2) as u8;
            }
            p.copy_from_slice(&h[..m]);
            p[m / 2] = 2;
        }
        "dense" => {
            h.fill(b'a');
            p.fill(b'a');
            p[m - 2] = b'b';
        }
        _ => unreachable!(),
    }
    (h, p, window)
}

fn prepared(q: &Pattern) -> [Factor; 2] {
    [
        Factor::new::<false>(q.bytes()),
        Factor::new::<true>(q.bytes()),
    ]
}

#[cfg(not(heap_probe))]
fn prep() {
    for m in [1, 8, 64, 512, 4096, 65536] {
        let p = vec![0xff; m];
        let mut q = Pattern::new(&p).unwrap();
        let reps = (256 * 1024 / m).min(8192);
        for round in 0..9 {
            for i in 0..2 {
                let extra = (i + round) % 2 == 1;
                let start = Instant::now();
                for _ in 0..reps {
                    q.replace(black_box(&p)).unwrap();
                    if extra {
                        black_box(prepared(&q));
                    }
                    black_box(&q);
                }
                let ns = start.elapsed().as_nanos();
                let method = if extra { "TwoWay" } else { "Kmp" };
                println!("prepare\t{m}\tboth\t{method}\t{round}\t{reps}\t{ns}\t0\t0");
            }
        }
    }
}

fn compare<const REV: bool>(case: &str, m: usize) {
    let (h, p, window) = fixture::<REV>(case, m);
    let dir = if REV { "rev" } else { "fwd" };
    let starts = 0..h.len() + 1 - m;
    let expected = reference::<REV>(&h, &p, starts.clone());
    let consumed = expected.map_or(h.len(), |i| if REV { h.len() - i } else { i + m });
    let offered = h.len().min(consumed.div_ceil(window) * window);
    #[cfg(heap_probe)]
    let (q, prep_calls, prep_bytes, live) =
        heap::measure(|| black_box(Pattern::new(black_box(&p)).unwrap()));
    #[cfg(not(heap_probe))]
    let q = Pattern::new(&p).unwrap();
    #[cfg(heap_probe)]
    let (current, calls, bytes, retained) =
        heap::measure(|| black_box(qat_fast::Pattern::new(black_box(&p)).unwrap()));
    #[cfg(heap_probe)]
    assert_eq!((calls, bytes, retained), (prep_calls, prep_bytes, live));
    #[cfg(not(heap_probe))]
    let current = qat_fast::Pattern::new(&p).unwrap();
    let factors = prepared(&q);
    let scan = |method| {
        search::<REV>(
            method,
            black_box(&h),
            black_box(&q),
            factors[usize::from(REV)],
            starts.clone(),
            black_box(&current),
            || window,
        )
    };
    for &method in METHODS {
        assert_eq!(scan(method), expected, "{case} {m} {method:?} {dir}");
        #[cfg(heap_probe)]
        {
            let (hit, calls, bytes, retained) = heap::measure(|| black_box(scan(method)));
            assert_eq!(hit, expected);
            assert_eq!((calls, bytes, retained), (0, 0, 0));
            let extra = if method == Method::TwoWay {
                size_of_val(&factors)
            } else {
                0
            };
            println!(
                "{case}\t{m}\t{dir}\t{method:?}\t{prep_calls}\t{prep_bytes}\t{live}\t{extra}\t{calls}\t{bytes}\t{consumed}\t{offered}"
            );
        }
    }
    #[cfg(not(heap_probe))]
    {
        let reps = (1024 * 1024 / consumed).clamp(1, 32768);
        for round in 0..9 {
            for i in 0..METHODS.len() {
                let method = METHODS[(round + i) % METHODS.len()];
                let start = Instant::now();
                for _ in 0..reps {
                    black_box(scan(method));
                }
                let ns = start.elapsed().as_nanos();
                println!(
                    "{case}\t{m}\t{dir}\t{method:?}\t{round}\t{reps}\t{ns}\t{consumed}\t{offered}"
                );
            }
        }
    }
}

pub fn run() {
    #[cfg(heap_probe)]
    {
        eprintln!(
            "Pattern={} Scan={}",
            size_of::<Pattern>(),
            size_of::<Scan>()
        );
        println!(
            "case\tm\tdir\tmethod\tprep_calls\tprep_bytes\tlive\tfactor_bytes\tscan_calls\tscan_bytes\tconsumed\toffered"
        );
    }
    #[cfg(not(heap_probe))]
    {
        println!("case\tm\tdir\tmethod\tround\treps\tbatch_ns\tconsumed\toffered");
        prep();
    }
    for &(case, m) in CASES {
        compare::<false>(case, m);
        compare::<true>(case, m);
    }
}
