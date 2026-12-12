//! R38. Bound the work between cancellation points independently of I/O.
use lodestone_regex::{Order, Progress, Regex};
use std::time::{Duration, Instant};

fn main() {
    let data = vec![b'a'; 1 << 19];
    for pattern in ["a+b", "(?<=aaa)a+(?=bbb$)"] {
        let re = Regex::new(pattern.as_bytes()).unwrap();
        for order in [Order::Forward, Order::Backward] {
            assert_eq!(re.scan(&data, order).resume(usize::MAX), Progress::Miss);
            let mut worst = Duration::ZERO;
            let mut retained = 0;
            let mut totals = Vec::new();
            for _ in 0..3 {
                let start = Instant::now();
                let mut stream = re.stream(order, 0..=usize::MAX);
                loop {
                    let pos = stream.next_offset();
                    let end = data.len().min(pos + 16384);
                    let tick = Instant::now();
                    let status = stream
                        .feed(pos, &data[pos..end], end == data.len(), 65536)
                        .unwrap();
                    worst = worst.max(tick.elapsed());
                    retained = retained.max(stream.retained());
                    match status {
                        Progress::Miss => break,
                        Progress::Yield | Progress::NeedInput => (),
                        _ => panic!("unexpected {status:?}"),
                    }
                }
                totals.push(start.elapsed());
            }
            println!(
                "{pattern} {order:?} retained {retained} B, longest grant {worst:?}, total {totals:?}"
            );
        }
    }
}
