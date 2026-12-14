//! Audit requested bytes on the test thread, including deallocation. The
//! caller borrows static data and retains one answer at a time. Separate
//! binaries (including other integration tests) keep their own allocator.
use lodestone_regex::{
    CaptureMatches, CaptureRegex, ErrorKind, InputError, LIMIT, Order, Overlap, Progress,
};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::hint::black_box;
use std::ops::Range;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
struct Heap {
    live: usize,
    peak: usize,
    calls: usize,
    invalid: bool,
}

thread_local! {
    static METER: Cell<Option<Heap>> = const { Cell::new(None) };
}

#[global_allocator]
static ALLOCATOR: Meter = Meter;
struct Meter;

// Never allocate, format errors or panic from allocator callbacks. The
// const, destructor-free TLS slot is enabled only for a measured closure.
fn charge(old: usize, new: usize) {
    let _ = METER.try_with(|slot| {
        if let Some(mut h) = slot.get() {
            h.invalid |= old > h.live;
            h.live = h.live.saturating_sub(old).saturating_add(new);
            h.peak = h.peak.max(h.live);
            h.calls = h.calls.saturating_add(usize::from(new != 0));
            slot.set(Some(h));
        }
    });
}

// SAFETY: all four operations forward the original pointer and layouts
// unchanged to System. The counters never read or alter user storage.
unsafe impl GlobalAlloc for Meter {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller supplies a valid nonzero layout.
        let p = unsafe { System.alloc(layout) };
        if !p.is_null() {
            charge(0, layout.size());
        }
        p
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the same layout and zeroing contract apply.
        let p = unsafe { System.alloc_zeroed(layout) };
        if !p.is_null() {
            charge(0, layout.size());
        }
        p
    }

    unsafe fn realloc(&self, p: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        // SAFETY: the old allocation and new size come from the caller.
        let next = unsafe { System.realloc(p, layout, size) };
        if !next.is_null() {
            charge(layout.size(), size);
        }
        next
    }

    unsafe fn dealloc(&self, p: *mut u8, layout: Layout) {
        // SAFETY: the caller supplies the matching pointer and layout.
        unsafe { System.dealloc(p, layout) }
        charge(layout.size(), 0);
    }
}

fn heap() -> Heap {
    METER.get().expect("inside a measured closure")
}

fn measure(op: impl FnOnce()) -> Heap {
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            METER.set(None);
        }
    }
    assert!(METER.replace(Some(Heap::default())).is_none());
    let guard = Reset;
    op();
    let total = heap();
    drop(guard);
    assert!(!total.invalid);
    assert_eq!(total.live, 0, "storage escaped its owner");
    total
}

static DATA: [u8; 262_144] = [b'a'; 262_144];

#[test]
fn iterations_borrow_the_slice_and_keep_no_per_hit_storage() {
    let mut prior = None;
    for data in [&DATA[..32], &DATA[..]] {
        let mut code = 0;
        let mut held = 0;
        let total = measure(|| {
            let re = CaptureRegex::new(b"(?=a)(?<one>a)").expect("compile");
            code = heap().live;
            let mut walk = re.matches(black_box(data), Order::Forward, Overlap::Allow);
            let mut warm = None;
            let mut credit = usize::MAX;
            for i in 0..data.len() {
                let hit = walk.resume_with_grant(&mut credit);
                let group = walk.get(1);
                assert_eq!(black_box(hit), Progress::Hit(i..i + 1));
                assert_eq!(black_box(group), Some(i..i + 1));
                if i == 1 {
                    warm = Some(heap());
                }
            }
            let ready = warm.expect("warmed both alternating queues");
            assert!(ready.live > code && code > 0);
            assert_eq!(heap(), ready, "no allocation or growth after warmup");
            held = ready.live;
            assert_eq!(walk.resume(100), Progress::Miss);
            assert_eq!(heap(), ready);
            drop(walk);
            assert_eq!(heap().live, code);
            // End the cap exactly on the final hit, then one step earlier.
            // The separate EOF search must never run on renewed credit.
            let cost = usize::MAX - credit;
            for budget in [cost, cost - 1] {
                let mut attempt = re
                    .matches(data, Order::Forward, Overlap::Allow)
                    .with_budget(budget);
                for i in 0..data.len() - 1 {
                    assert_eq!(attempt.resume(100), Progress::Hit(i..i + 1));
                }
                let before = heap();
                let last = attempt.resume(100);
                if budget == cost {
                    assert_eq!(last, Progress::Hit(data.len() - 1..data.len()));
                    assert_eq!(attempt.get(1), Some(data.len() - 1..data.len()));
                } else {
                    assert_eq!(last, Progress::Exhausted);
                }
                assert_eq!(attempt.resume(100), Progress::Exhausted);
                assert_eq!(attempt.get(1), None);
                assert_eq!(heap(), before);
                drop(attempt);
                assert_eq!(heap().live, code);
            }
        });
        if let Some(small) = prior {
            assert_eq!((code, held, total), small);
        }
        prior = Some((code, held, total));
        let inline = size_of::<CaptureRegex>()
            + size_of::<CaptureMatches>()
            + size_of::<Progress>()
            + size_of::<Option<Range<usize>>>();
        println!(
            "{} borrowed + {inline} inline + {held} heap ({code} compiled). Peak {total:?}",
            data.len()
        );
    }
}

#[test]
fn reverse_replay_keeps_neither_skipped_candidates_nor_prior_answers() {
    let total = measure(|| {
        let re = CaptureRegex::new(b"(?<pair>aa)|(a)").expect("compile");
        let mut walk = re.matches(&DATA[..511], Order::Backward, Overlap::Disallow);
        assert_eq!(walk.resume(100_000), Progress::Hit(510..511));
        assert_eq!(walk.get(1), None);
        assert_eq!(walk.resume(100_000), Progress::Hit(508..510));
        let warm = heap();
        for start in (0..508).step_by(2).rev() {
            assert_eq!(walk.resume(100_000), Progress::Hit(start..start + 2));
            assert_eq!(walk.get(1), Some(start..start + 2));
        }
        assert_eq!(walk.resume(0), Progress::Miss);
        assert_eq!(heap(), warm);
    });
    assert!(total.calls > 0);
}

#[test]
fn one_long_capture_and_a_cancelled_retry_keep_only_offsets() {
    let mut prior = None;
    for data in [&DATA[..32], &DATA[..]] {
        let total = measure(|| {
            let re = CaptureRegex::new(b"^(?<run>a+)$").expect("compile");
            let code = heap().live;
            let mut walk = re.matches(black_box(data), Order::At(0), Overlap::Disallow);
            let mut credit = usize::MAX;
            assert_eq!(
                walk.resume_with_grant(&mut credit),
                Progress::Hit(0..data.len())
            );
            assert_eq!(walk.get(1), Some(0..data.len()));
            let held = heap().live;
            drop(walk);
            assert_eq!(heap().live, code);
            let mut cancelled = re.scan(data, Order::At(0));
            assert_eq!(cancelled.resume(usize::MAX - credit - 1), Progress::Yield);
            assert_eq!(cancelled.get(1), None);
            assert_eq!(heap().live, held);
            drop(cancelled);
            assert_eq!(heap().live, code);
        });
        if let Some(small) = prior {
            assert_eq!(total, small);
        }
        prior = Some(total);
        println!(
            "{} borrowed, one capture plus cancelled retry {total:?}",
            data.len()
        );
    }
}

#[test]
fn maximum_program_charges_the_fanout_and_releases_on_cancellation() {
    // 2,046 optional bytes (two ops apiece), two tags, end and accept.
    let mut code = 0;
    let mut compile_peak = 0;
    let mut cost = 0;
    let total = measure(|| {
        let re = CaptureRegex::new(b"(?<row>(?:a?){2046})$").expect("exactly full");
        code = heap().live;
        compile_peak = heap().peak;
        assert!(code > LIMIT && code <= LIMIT * 64 + 64);
        let mut walk = re.matches(b"aa", Order::At(0), Overlap::Allow);
        let mut grant = 100_000;
        assert_eq!(walk.resume_with_grant(&mut grant), Progress::Hit(0..2));
        assert_eq!(walk.get(1), Some(0..2));
        cost = 100_000 - grant;
        drop(walk);
        assert_eq!(heap().live, code);
        for budget in [cost - 1, cost] {
            let mut attempt = re.scan(b"aa", Order::At(0)).with_budget(budget);
            let result = attempt.resume(100_000);
            if budget == cost {
                assert_eq!(result, Progress::Hit(0..2));
                assert_eq!(attempt.get(1), Some(0..2));
            } else {
                assert_eq!(result, Progress::Exhausted);
                assert_eq!(attempt.get(1), None);
            }
            drop(attempt);
            assert_eq!(heap().live, code);
        }
        let mut pending = re.scan(b"aa", Order::At(0));
        assert_eq!(pending.resume(cost - 1), Progress::Yield);
        assert_eq!(pending.get(1), None);
        drop(pending);
        assert_eq!(heap().live, code);
    });
    println!(
        "fanout cost {cost}, retained code {code}, compile peak {compile_peak}, total {total:?}"
    );
    let refusal = measure(|| {
        let err = CaptureRegex::new(b"^(?<row>(?:a?){2046})$").expect_err("one over");
        assert_eq!(err.kind, ErrorKind::Limit);
    });
    assert!(refusal.calls > 0);
}

#[test]
fn stream_charges_the_history_and_rejects_a_cut_without_copying() {
    // Both horizons, two assertions, one pair of tags, end and accept.
    let mut held = 0;
    let total = measure(|| {
        let re = CaptureRegex::new(b"(?<=a{2045})(?<mark>)(?=a{2045}$)").expect("full program");
        let baseline = heap().live;
        let clone = black_box(re.clone());
        assert_eq!(heap().live, baseline + "mark".len(), "only names copied");
        drop(clone);
        assert_eq!(heap().live, baseline);
        let mut stream = re.stream(Order::At(2045), 2045..=2045);
        assert_eq!(
            stream.feed(0, &DATA[..4090], false, 100_000),
            Ok(Progress::NeedInput)
        );
        assert_eq!(stream.retained(), 4090);
        assert_eq!(stream.get(1), None);
        let warm = heap();
        assert_eq!(
            stream.feed(4091, &DATA, true, 100_000),
            Err(InputError::Offset { expected: 4090 })
        );
        assert_eq!(heap(), warm);
        assert_eq!(stream.retained(), 4090);
        assert_eq!(stream.feed(4090, &DATA, false, 100_000), Ok(Progress::Miss));
        assert_eq!(stream.retained(), 4091);
        held = heap().live;
        stream.restart(Order::At(2045), 2045..=2045, 100_000);
        assert_eq!(stream.retained(), 0);
        assert_eq!(heap().live, held, "restart retains scratch capacity");
        assert_eq!(
            stream.feed(0, &DATA[..4090], true, 100_000),
            Ok(Progress::Hit(2045..2045))
        );
        assert_eq!(stream.get(1), Some(2045..2045));
        let settled = heap();
        assert_eq!(
            stream.feed(stream.next_offset(), &DATA, true, 100_000),
            Err(InputError::ChangedEnd)
        );
        assert_eq!(heap(), settled);
        assert_eq!(stream.get(1), Some(2045..2045));
        stream.restart(Order::At(2045), 2045..=2045, 100_000);
        assert_eq!(
            stream.feed(0, &DATA[..4090], false, 100_000),
            Ok(Progress::NeedInput)
        );
        drop(stream);
        assert_eq!(heap().live, baseline);
    });
    println!("horizons {held} retained, {total:?}");
}
