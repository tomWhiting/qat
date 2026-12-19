//! Keep the two ends on their moving rims, even past the window edge.
//! Each displayed interval must pick back to its source. The direct walk
//! below treats each stroke separately, including during reversal.
#[path = "continuity_trial/mod.rs"]
mod continuity_trial;

use continuity_trial::{KNOTS, Link, Piece};
use lorien::{Error, Knot, Line, Point, Trace};

type Rim = (Point, f64);
const EPS: f64 = 1e-8;

fn stations(w: f64, h: f64, t: f64) -> Result<[Rim; 2], Error> {
    if !(0.0..=1.).contains(&t) {
        return Err(Error::Fraction);
    }
    let r = 36_f64.min(w * 0.077).min(h * 0.059);
    // Supply moving rims continuously. Switching the caller's anchors
    // at a width threshold would make a perfectly attached line jump.
    let wide = ((w - 390.) / 390.).clamp(0., 1.);
    let at = |x, y| Point::new(x * w, y * h);
    let small = 20_f64.min(w * wide.mul_add(-0.023, 0.045)).min(h * 0.032);
    let near = at(0.445, 0.42)
        .toward(at(0.44, 0.47), wide)
        .toward(at(0.5, 0.735), t);
    let far = at(0.815, 0.515)
        .toward(at(0.826, 0.34), wide)
        .toward(at(1.12, 0.735), t);
    let radius = |factor: f64| t.mul_add(small, ((1. - t) * r).mul_add(factor, 3.));
    Ok([(near, radius(1.22)), (far, radius(0.88))])
}

fn cable([a, b]: [Rim; 2]) -> Result<Link, Error> {
    Link::between(a, b, (b.0.y - a.0.y) * 0.35)
}

// Free an interval from the far end of the stem. Its tip turns out as
// the moving junction carries the remaining line towards the near rim.
fn branch(root: Piece<'_>, t: f64) -> Result<[Piece<'_>; 3], Error> {
    if !(0.0..=1.).contains(&t) {
        return Err(Error::Fraction);
    }
    let [prefix, tail] = root.split(0.68)?;
    let [stem, arm] = prefix.split((-t).mul_add(0.3, 1.))?;
    let pivot = stem.anchor(1.)?;
    let tip = arm.anchor(1.)?;
    let (sin, cos) = (-t * std::f64::consts::FRAC_PI_2).sin_cos();
    let (x, y) = (tip.x - pivot.x, tip.y - pivot.y);
    let end = Point::new(
        (-sin).mul_add(y, cos.mul_add(x, pivot.x)),
        cos.mul_add(y, sin.mul_add(x, pivot.y)),
    );
    Ok([
        stem,
        arm.place(pivot, end)?,
        tail.place(pivot, tail.anchor(1.)?)?,
    ])
}

fn intervals(root: Piece<'_>, t: f64) -> Result<[Piece<'_>; 3], Error> {
    if !(0.0..=1.).contains(&t) {
        return Err(Error::Fraction);
    }
    let [left, rest] = root.split(0.25)?;
    let [middle, right] = rest.split(2. / 3.)?;
    let shift = |p: Point| Point::new(p.x, t.mul_add(40., p.y));
    Ok([
        left,
        middle.place(shift(middle.anchor(0.)?), shift(middle.anchor(1.)?))?,
        right,
    ])
}

fn rejoin([a, b, c]: [Piece<'_>; 3]) -> Result<Piece<'_>, Error> {
    a.join(b)?.join(c)
}

// Independent projections onto the submitted segments. A stray connector
// between intervals or an inverse using the old frame changes the answer.
fn distance(piece: Piece<'_>, q: Point) -> f64 {
    let mut prev: Option<Point> = None;
    let mut best = f64::INFINITY;
    piece.stroke(|p| {
        let projected = prev.map_or(p, |a| {
            let (dx, dy) = (p.x - a.x, p.y - a.y);
            let t = (q.x - a.x).mul_add(dx, (q.y - a.y) * dy) / dx.mul_add(dx, dy * dy);
            a.toward(p, t.clamp(0., 1.))
        });
        best = best.min(q.distance(projected));
        prev = Some(p);
    });
    best
}

fn verify(parts: &[Piece<'_>; 3], key: u64, cut: [f64; 4]) -> Result<(), Error> {
    for (&piece, range) in parts.iter().zip(cut.windows(2)) {
        for f in [0., 0.375, 1.] {
            let mark = piece.anchor(f)?;
            let (id, address, hit) = piece.pick(mark)?;
            assert_eq!(id, key);
            assert!((address - f.mul_add(range[1] - range[0], range[0])).abs() < EPS);
            assert!(hit.distance(mark) < EPS);
            assert!(distance(piece, mark) < EPS);
            let near = Point::new(mark.x + 2., mark.y - 3.);
            let (_, _, picked) = piece.pick(near)?;
            assert!((near.distance(picked) - distance(piece, near)).abs() < EPS);
        }
    }
    Ok(())
}

#[test]
fn open_past_the_edge_split_and_retrace_both_rims() -> Result<(), Error> {
    for (w, h) in [
        (320., 554.),
        (390., 610.),
        (780., 540.),
        (1300., 600.),
        (1920., 1080.),
    ] {
        for i in 0..=100 {
            let t = f64::from(i) / 100.;
            let rims = stations(w, h, t)?;
            let mut scratch = [Knot::default(); KNOTS];
            let line = cable(rims)?.measure(&mut scratch, 1.)?;
            let root = Piece::new(17, line);
            let parts = branch(root, t)?;
            let [stem, arm, tail] = parts;
            assert!(stem.anchor(1.)?.distance(arm.anchor(0.)?) < EPS);
            assert!(stem.anchor(1.)?.distance(tail.anchor(0.)?) < EPS);
            for (p, (centre, r)) in [stem.anchor(0.)?, tail.anchor(1.)?].into_iter().zip(rims) {
                assert!((centre.distance(p) - r).abs() < EPS);
                for piece in parts {
                    assert!(distance(piece, centre) >= r - EPS);
                }
            }
            verify(&parts, 17, [0., 0.68 * ((-t).mul_add(0.3, 1.)), 0.68, 1.])?;
            if i == 100 {
                assert!(tail.anchor(1.)?.x > w);
                assert!(distance(arm, tail.anchor(0.5)?) > 10.);
                assert!(matches!(rejoin(parts), Err(Error::Unrelated)));
            }
        }
    }
    Ok(())
}

#[test]
fn a_timeline_can_divide_without_drawing_or_picking_across_the_gap() -> Result<(), Error> {
    let trace = Trace::<2>::through(&[[0., 0.], [400., 0.]])?;
    let root = Piece::new(23, trace.line());
    for t in [0., 0.25, 0.78, 0.25, 0., 1., 0.] {
        let parts = intervals(root, t)?;
        verify(&parts, 23, [0., 0.25, 0.75, 1.])?;
        if t == 0. {
            assert_eq!(rejoin(parts)?.anchor(0.5)?, Point::new(200., 0.));
        } else {
            let gap = Point::new(100., 20. * t);
            for piece in parts {
                assert!(distance(piece, gap) > 19. * t);
                assert!(piece.pick(gap)?.2.distance(gap) > 19. * t);
            }
            // Broken control: one continuous stroke silently bridges the gap.
            let chord = Trace::<2>::through(&[parts[0].anchor(1.)?, parts[1].anchor(0.)?])?;
            assert!(chord.line().nearest(gap)?.point.distance(gap) < EPS);
        }
    }
    Ok(())
}

fn sample(w: f64, h: f64, t: f64) -> Result<[Point; 4], Error> {
    let mut scratch = [Knot::default(); KNOTS];
    let line = cable(stations(w, h, t)?)?.measure(&mut scratch, 1.)?;
    let root = Piece::new(17, line);
    let parts = branch(root, t)?;
    if t == 0. {
        let joined = rejoin(parts)?;
        line.walk(|p, _| assert!(distance(joined, p) < EPS));
    }
    Ok([
        parts[0].anchor(0.)?,
        parts[1].anchor(0.)?,
        parts[1].anchor(1.)?,
        parts[2].anchor(1.)?,
    ])
}

#[test]
fn reverse_resize_and_skip_motion_without_losing_the_same_branch() -> Result<(), Error> {
    let at = |t| sample(1300., 600., t);
    let direct = at(1.)?;
    let first = at(0.)?;
    let mid = at(0.43)?;
    let later = at(0.72)?;
    let resized = sample(390., 610., 0.72)?;
    assert_ne!(resized, later);
    assert_eq!(at(0.72)?, later);
    assert_eq!(at(0.43)?, mid);
    assert_eq!(at(0.)?, first);
    assert_eq!(at(1.)?, direct);
    for (t, p) in [(0., first), (0.43, mid), (1., direct)] {
        println!("progress {t} · near, junction, tip, far {p:.2?}");
    }
    Ok(())
}

fn at_x(line: Line<'_>, x: f64) -> f64 {
    let mut last: Option<Point> = None;
    let mut y = f64::NAN;
    line.walk(|p, _| {
        if let Some(a) = last
            && a.x <= x
            && p.x >= x
        {
            y = a.toward(p, (x - a.x) / (p.x - a.x)).y;
        }
        last = Some(p);
    });
    y
}

#[test]
fn resize_does_not_exchange_a_straight_line_for_a_bend() -> Result<(), Error> {
    let height = |h| {
        let mut scratch = [Knot::default(); KNOTS];
        let line = cable(stations(1300., h, 0.)?)?.measure(&mut scratch, 1.)?;
        Ok::<_, Error>(at_x(line, 760.))
    };
    let jump = (height(601.)? - height(600.)?).abs();
    println!("one-pixel resize · displacement {jump:.6} px");
    assert!(jump < 1.);
    // Include the old narrow/wide handoff in the middle of a split.
    for t in [0., 0.25, 0.43, 0.5, 0.75, 1.] {
        let mut previous = sample(390., 610., t)?;
        for width in 391..=780 {
            let next = sample(f64::from(width), 610., t)?;
            for (p, q) in previous.into_iter().zip(next) {
                assert!(p.distance(q) < 2., "width {width}: {p:?} -> {q:?}");
            }
            previous = next;
        }
    }
    Ok(())
}

#[test]
fn bound_chord_error_at_full_bend_and_double_stretch() -> Result<(), Error> {
    let origin = Point::default();
    let curve = Link::between((origin, 8.), (Point::new(528., 0.), 8.), 96.)?;
    let mut scratch = [Knot::default(); KNOTS];
    for (scale, expected) in [(1., 33), (4., 65)] {
        let line = curve.measure(&mut scratch, scale)?;
        let piece = Piece::new(17, line).place(Point::new(16., 0.), Point::new(1040., 0.))?;
        let mut knots = 0;
        piece.stroke(|_| knots += 1);
        assert_eq!(knots, expected);
        let mut worst = 0_f64;
        // Independent of the sampler, including the centre of each chord.
        for i in 0..=4096 {
            let t = f64::from(i) / 4096.;
            let exact = Point::new(t.mul_add(1024., 16.), 768. * t * (1. - t));
            worst = worst.max(distance(piece, exact) * scale);
        }
        println!("{scale}x · {knots} knots · maximum sampled error {worst:.6} display px");
        assert!(worst > 0.18 && worst <= 0.25);
    }
    Ok(())
}

#[test]
fn identical_point_and_storage_cannot_excuse_a_changed_subject() -> Result<(), Error> {
    let trace = Trace::<3>::through(&[[0., 0.], [40., 20.], [90., 0.]])?;
    let original = Piece::new(17, trace.line());
    let mut parts = branch(original, 0.)?;
    let other = branch(Piece::new(18, trace.line()), 0.)?;
    assert_eq!(parts[1].anchor(0.)?, other[1].anchor(0.)?);
    assert_eq!(parts[1].anchor(0.)?, parts[1].anchor(1.)?);
    parts[1] = other[1];
    assert!(matches!(rejoin(parts), Err(Error::Unrelated)));
    let joined = rejoin(branch(original, 0.)?)?;
    assert_eq!(joined.pick(Point::new(40., 20.))?.0, 17);
    Ok(())
}

#[test]
fn refusal_preserves_the_last_usable_stroke() -> Result<(), Error> {
    let rims = stations(1300., 600., 0.5)?;
    let curve = cable(rims)?;
    let mut current = [Knot::default(); KNOTS];
    let mut spare = [Knot::default(); KNOTS];
    let line = curve.measure(&mut current, 4.)?;
    let original = Piece::new(17, line);
    let saved = original.anchor(0.375)?;
    for bad in [f64::NAN, f64::INFINITY, -1., 1.5] {
        assert!(matches!(branch(original, bad), Err(Error::Fraction)));
        assert!(matches!(intervals(original, bad), Err(Error::Fraction)));
        assert!(matches!(original.split(bad), Err(Error::Fraction)));
    }
    assert!(matches!(
        Link::between(rims[0], rims[0], 0.),
        Err(Error::Crossing)
    ));
    assert!(matches!(
        Link::between(rims[0], rims[1], f64::NAN),
        Err(Error::Coordinate)
    ));
    assert!(matches!(
        curve.measure(&mut spare, 0.),
        Err(Error::Coordinate)
    ));
    assert!(matches!(
        curve.measure(&mut spare[..64], 4.),
        Err(Error::Capacity)
    ));
    assert!(matches!(
        curve.measure(&mut spare, 8.),
        Err(Error::Capacity)
    ));
    assert!(matches!(
        original.place(saved, saved),
        Err(Error::Precision)
    ));
    assert!(matches!(
        original.place(saved, Point::new(4000., 0.)),
        Err(Error::Capacity)
    ));
    assert_eq!(original.anchor(0.375)?, saved);
    let (key, f, hit) = original.pick(saved)?;
    assert_eq!(key, 17);
    assert!((f - 0.375).abs() < EPS && hit.distance(saved) < EPS);
    Ok(())
}
