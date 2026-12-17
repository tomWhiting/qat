use super::*;
use ink::{PAPER, Share};

fn approx(a: f32, b: f32) {
    assert!((a - b).abs() < 0.001, "{a} != {b}")
}

#[test]
fn merged_ink_is_a_partition_for_any_slice() {
    for count in 1..=12 {
        let share = |i, fold| Share {
            index: i as f32,
            count: count as f32,
            fold,
        };
        for a in -16..16 {
            for b in a + 1..=16 {
                let top = a as f32 / 16.;
                let bottom = b as f32 / 16.;
                let mut end = top;
                for i in 0..count {
                    let s = share(i, 1.);
                    // A slice entirely outside a band maps to a point on
                    // the seam. Only positive lengths deposit any ink.
                    assert!(s.project(top) <= s.project(bottom));
                    if s.project(top) < s.project(bottom) {
                        approx(s.project(top), end);
                        end = s.project(bottom);
                    }
                    for t in [0., 0.125, 0.5, 0.875] {
                        let open = share(i, t);
                        assert!(open.project(top) <= open.project(bottom));
                        if t == 0. {
                            approx(open.project(top), top);
                            approx(open.project(bottom), bottom)
                        }
                    }
                }
                approx(end, bottom);
            }
        }
    }
}

fn piece() -> Field {
    let mut f = Field::default();
    // A dot and a stem share a column, with clear air in between.
    f.glyphs
        .push(Glyph::cut(&[255, 0, 0, 255, 255, 255], 1, 6., 0., 3., 3.));
    for row in 0..9 {
        for col in 0..3 {
            let source = if col == 1 && row % 3 == 1 {
                77
            } else {
                row * 3 + col
            };
            f.add(row, row / 3, source, if col == 0 { 0. } else { 0.35 });
            for _ in 0..=col {
                f.letter(0)
            }
        }
    }
    f
}
fn view(z: f32) -> View {
    View {
        w: 680.,
        h: 440.,
        scale: 1.,
        held: 13,
        z,
    }
}

#[test]
fn identical_glyphs_do_not_make_a_connection() {
    let mut f = piece();
    f.layout(&view(2.));
    for (i, p) in f.places.iter().enumerate() {
        assert_eq!(
            f.pick((f.edge(i, 0) + f.edge(i, p.letters.len())) / 2., p.pos.y),
            i
        );
    }
    f.layout(&view(3.));
    for (i, p) in f.places.iter().enumerate() {
        let shared = [4, 13, 22].contains(&i);
        assert_eq!(p.pos.share.count == 3., shared);
        if shared {
            approx(p.pos.left, f.edge(13, 0));
            approx(p.pos.y, f.places[13].pos.y);
        }
    }
    assert_eq!(f.places[16].pos.open, 0.);
    let x = f.edge(13, 1);
    f.rows[5].inspect = 1.;
    f.layout(&view(3.));
    assert_eq!(f.places[16].pos.open, 1.);
    approx(f.edge(13, 1), x);
    for i in 0..=100 {
        f.layout(&view(2. + i as f32 / 100.));
        assert_eq!(
            f.places[16].pos.open, 1.,
            "an opened comparison should stay readable"
        );
    }
}

#[test]
fn ordering_and_fit_survive_a_change_of_distance() {
    let mut f = piece();
    for (w, h) in [(320., 680.), (1120., 580.), (1024., 210.)] {
        for tick in 0..=300 {
            let v = View {
                w,
                h,
                ..view(tick as f32 / 100.)
            };
            f.layout(&v);
            let mut previous = 0.;
            for i in [4, 13, 22] {
                let y = f.places[i].pos.y;
                assert!((previous..=h).contains(&y));
                previous = y;
            }
            for (i, p) in f.places.iter().enumerate() {
                assert!(p.pos.left >= 0. && f.edge(i, p.letters.len()) <= w);
                assert!((0.0..=h).contains(&p.pos.y));
            }
        }
    }
}

#[test]
fn the_frame_is_independent_of_the_route_taken() {
    let mut f = piece();
    let mut c = Canvas::default();
    let mut hash = |z| {
        let v = view(z);
        c.clear(v.w as usize, v.h as usize);
        f.layout(&v);
        f.paint(&mut c, &v);
        assert!(c.pixels.iter().any(|&p| p != PAPER));
        c.pixels
            .iter()
            .fold(0_u64, |h, &p| h.wrapping_mul(31).wrapping_add(p as u64))
    };
    let stops = [0., 0.24, 0.61, 1., 1.25, 1.5, 1.75, 2., 2.44, 2.85, 3.];
    let forward = stops.map(&mut hash);
    for (i, &z) in stops.iter().enumerate().rev() {
        assert_eq!(forward[i], hash(z));
        if i > 0 {
            assert_ne!(forward[i], forward[i - 1])
        }
    }
}
