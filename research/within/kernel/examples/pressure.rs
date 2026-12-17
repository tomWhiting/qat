// Rebuild every command. Move one mark, then all 10,000. Check each image
// against a forced redraw. Keep comparison and printing outside timing.
use std::time::Instant;
use within_kernel::{Kernel, Shape, ink::BLUE};

fn draw(k: &mut Kernel, frame: usize, all: bool) {
    let s = k.begin(1600, 1600);
    for i in 0..10_000 {
        let dx = if all || i == 5050 {
            (frame % 8) as f32 * 0.25
        } else {
            0.
        };
        let x = (i % 100 * 16) as f32 + dx + 2.;
        let y = (i / 100 * 16) as f32 + 2.;
        match i % 4 {
            0 => s.circle([x + 6., y + 6.], 6., BLUE),
            1 => s.rect(x, x + 12., y, y + 12., BLUE),
            2 => s.push(
                Shape::Triangle([[x, y + 12.], [x + 6., y], [x + 12., y + 12.]]),
                BLUE,
            ),
            _ => s.push(Shape::Line([x, y], [x + 12., y + 12.], 1.), BLUE),
        }
    }
    k.finish(&[]);
}

fn main() {
    for all in [false, true] {
        let mut k = Kernel::default();
        let mut reference = Kernel::default();
        let mut times = [0; 100];
        let mut peak = 0;
        for i in 0..104 {
            let start = Instant::now();
            draw(&mut k, i, all);
            let elapsed = start.elapsed().as_micros();
            reference.invalidate();
            draw(&mut reference, i, all);
            assert!(k.pixels() == reference.pixels(), "frame {i}");
            if i >= 4 {
                times[i - 4] = elapsed;
                let [l, t, r, b] = k.damage();
                peak = peak.max((r - l) * (b - t) * 4);
            }
        }
        times.sort_unstable();
        println!(
            "{} moving, p50 {} us, p95 {} us, largest damage {peak} bytes",
            if all { 10000 } else { 1 },
            times[49],
            times[94]
        );
        if !all {
            assert!(peak <= 1024);
        }
    }
}
