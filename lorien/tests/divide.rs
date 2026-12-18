use lorien::{Area, Axis, Error, Frame, Knot, Line, MAX_DEPTH, Point};

const fn pt(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn assert_near(actual: Point, expected: Point) {
    assert!(
        actual.distance(expected) < 1e-9,
        "{actual:?} != {expected:?}"
    );
}

#[test]
fn two_directions_one_frame_no_cracks() -> Result<(), Error> {
    let root = Area::Root(Frame::new(pt(100., 42.), pt(913., 80.), pt(-25., 604.))?);
    let mut buf = [Knot::default(); 9];
    let mut across = [Knot::default(); 5];
    let transverse = Line::through(
        &mut across,
        &[pt(1., 0.5), pt(0.61, 0.7), pt(0.13, 0.3), pt(0., 0.6)],
    )?;
    for phase in 0..=16 {
        let line = Line::sample(&mut buf, |y| {
            pt(
                f64::mul_add(
                    (f64::from(phase) - 8.) * 0.04,
                    4.0f64.mul_add(-(y - 0.5).powi(2), 1.),
                    0.5,
                ),
                y,
            )
        })?;
        let split = root.divide(if phase % 2 == 0 { line.reverse() } else { line })?;
        let [left, right] = split.parts();
        assert_eq!(split.axis(), Axis::Across);
        let deep = right.divide(transverse)?;
        assert_eq!(deep.axis(), Axis::Down);
        let [above, below] = deep.parts();
        for tick in 0..=200 {
            let t = f64::from(tick) / 200.;
            let boundary = split.edge(t)?;
            assert_eq!(boundary, left.at(1., t)?);
            assert_eq!(boundary, right.at(0., t)?);
            assert_eq!(split.pick(boundary)?, 0);
            assert_eq!(above.at(t, 1.)?, below.at(t, 0.)?);
            assert_eq!(deep.pick(deep.edge(t)?)?, 0);
            assert_near(above.local(above.at(t, 0.83)?)?, pt(t, 0.83));
            assert_near(below.local(below.at(t, 0.31)?)?, pt(t, 0.31));
        }
        for ix in 0..=48 {
            for iy in 0..=32 {
                let pos = root.at(f64::from(ix) / 48., f64::from(iy) / 32.)?;
                let owner = match split.pick(pos)? {
                    0 => &left,
                    _ if deep.pick(pos)? == 0 => &above,
                    _ => &below,
                };
                let uv = owner.local(pos)?;
                assert_near(owner.at(uv.x, uv.y)?, pos);
                let owners = [&left, &above, &below]
                    .into_iter()
                    .filter(|part| part.local(pos).is_ok())
                    .count();
                assert!(owners >= 1);
                if owners > 1 {
                    let q = root.local(pos)?;
                    assert!(
                        split.edge(q.y)?.distance(pos) < 1e-9
                            || deep.edge(right.local(pos)?.x)?.distance(pos) < 1e-9
                    );
                }
            }
        }
    }
    Ok(())
}

#[test]
fn independently_add_the_ink_on_each_side() -> Result<(), Error> {
    let root = Area::rect(pt(30., 10.), 200., 120.)?;
    let mut buf = [Knot::default(); 5];
    let line = Line::through(
        &mut buf,
        &[
            pt(0.5, -1.),
            pt(0.5, 0.),
            pt(0.875, 0.5),
            pt(0.5, 1.),
            pt(0.5, 2.),
        ],
    )?;
    let inner = line.split(1. / line.length())?[1];
    let cut = inner.split((inner.length() - 1.) / inner.length())?[0];
    for seam in [cut, cut.reverse()] {
        let split = root.divide(seam)?;
        let [left, right] = split.parts();
        let mut total = 0.0;
        for (part, side, target) in [(&left, 1., 16500.), (&right, 0., 7500.)] {
            let points = [
                part.at(side, 0.)?,
                part.at(side, 0.5)?,
                part.at(side, 1.)?,
                part.at(1. - side, 1.)?,
                part.at(1. - side, 0.)?,
                part.at(side, 0.)?,
            ];
            let mut perimeter = [Knot::default(); 6];
            let polygon = Line::through(&mut perimeter, &points)?.enclose()?;
            let size = polygon.signed_area().abs();
            assert!((size - target).abs() < 1e-9);
            total += size;
        }
        assert!((total - 24_000.).abs() < 1e-9);
    }
    Ok(())
}

#[test]
fn loops_work_as_lines_but_cannot_divide_a_rectangular_space() -> Result<(), Error> {
    let parent = Area::rect(pt(0., 0.), 400., 320.)?;
    let mut buf = [Knot::default(); 5];
    for points in [
        [
            pt(0.5, 0.),
            pt(0.8, 0.2),
            pt(0.5, 0.3),
            pt(0.2, 0.2),
            pt(0.5, 0.),
        ],
        [
            pt(0.5, 0.),
            pt(0.8, 0.5),
            pt(0.5, 0.3),
            pt(0.2, 0.6),
            pt(0.5, 1.),
        ],
        [
            pt(0.5, 0.),
            pt(0.8, 0.5),
            pt(0.5, 0.5),
            pt(0.2, 0.6),
            pt(0.5, 1.),
        ],
        [
            pt(0.5, 0.),
            pt(0.8, 0.2),
            pt(0., 0.5),
            pt(0.2, 0.6),
            pt(0.5, 1.),
        ],
        [
            pt(0.5, 0.),
            pt(0.8, 0.2),
            pt(0.5, 0.5),
            pt(0.2, 0.6),
            pt(0.5, 0.999_999),
        ],
    ] {
        let trace = Line::through(&mut buf, &points)?;
        assert_eq!(parent.divide(trace).err(), Some(Error::Crossing));
    }
    assert_eq!(parent.at(-0.0001, 0.), Err(Error::Fraction));
    assert_eq!(parent.local(pt(0., -1.)), Err(Error::Outside));
    assert_eq!(Area::rect(pt(0., 0.), 1., 0.).err(), Some(Error::Precision));
    Ok(())
}

fn deeper(parent: &Area<'_>, line: Line<'_>, depth: u8) -> Result<(), Error> {
    assert_eq!(parent.depth(), depth);
    if depth == MAX_DEPTH {
        assert_eq!(parent.divide(line).err(), Some(Error::Depth));
        assert_near(parent.local(parent.at(0.5, 0.5)?)?, pt(0.5, 0.5));
    } else {
        let division = parent.divide(line)?;
        deeper(&division.parts()[0], line, depth + 1)?;
    }
    Ok(())
}

#[test]
fn nested_budget() -> Result<(), Error> {
    let root = Area::rect(pt(0., 0.), 1024., 1024.)?;
    let mut buf = [Knot::default(); 2];
    let line = Line::sample(&mut buf, |y| pt(0.5, y))?;
    deeper(&root, line, 0)
}

#[test]
fn a_narrow_strip_must_still_have_an_inside() -> Result<(), Error> {
    let parent = Area::rect(pt(640., 400.), 800., 240.)?;
    let mut buf = [Knot::default(); 3];
    let thin = Line::sample(&mut buf, |t| pt(1e-22, t))?;
    assert_eq!(parent.divide(thin).err(), Some(Error::Precision));
    let steep = Line::through(&mut buf, &[pt(0.8, 0.), pt(0.1, 1e-22), pt(0.7, 1.)])?;
    assert_eq!(parent.divide(steep).err(), Some(Error::Precision));
    let large = Area::rect(pt(1e11, 1e11), 0.01, 0.01);
    assert_eq!(large.err(), Some(Error::Precision));
    Ok(())
}

#[test]
fn recover_both_sides_at_large_offsets() -> Result<(), Error> {
    let parent = Area::rect(pt(123_456.789, 300_000.001), 1024., 720.)?;
    let mut buf = [Knot::default(); 3];
    let line = Line::through(&mut buf, &[pt(0.14, 0.), pt(0.32, 0.47), pt(0.95, 1.)])?;
    let split = parent.divide(line)?;
    let [left, right] = split.parts();
    for i in 0..=256 {
        let t = f64::from(i) / 256.;
        let world = split.edge(t)?;
        assert_near(left.local(world)?, pt(1., t));
        assert_near(right.local(world)?, pt(0., t));
        assert_eq!(split.pick(world)?, 0);
    }
    Ok(())
}

#[test]
fn the_picked_child_always_accepts_the_point_at_the_roundoff_limit() -> Result<(), Error> {
    let root = Area::rect(pt(0., 0.), 1., 1.)?;
    let mut buf = [Knot::default(); 2];
    for width in [0.0384, 0.5, 0.9616] {
        for swap in [false, true] {
            let at = |x, y| if swap { pt(y, x) } else { pt(x, y) };
            let split = root.divide(Line::through(&mut buf, &[at(width, 0.), at(width, 1.)])?)?;
            let children = split.parts();
            let limit = 12.0_f64.mul_add(f64::EPSILON, width);
            for (x, owner) in [(limit, 0), (limit.next_down(), 0), (limit.next_up(), 1)] {
                let p = at(x, 0.5);
                let i = split.pick(p)?;
                assert_eq!(i, owner);
                let q = children[i].local(p)?;
                assert_near(children[i].at(q.x, q.y)?, p);
            }
        }
    }
    Ok(())
}

// The second seam is straight locally. Projected through its moving parent,
// it is a parabola. Compare drawing, layout and input with that parabola.
#[test]
fn nested_attachment_follows_a_bend_and_retraces_it_after_an_edit() -> Result<(), Error> {
    let root = Area::rect(Point::default(), 1024., 512.)?;
    let mut outer = [Knot::default(); 2];
    let mut inner = [Knot::default(); 2];
    let local = Line::through(&mut inner, &[[0., 0.25], [1., 0.75]])?;
    let mut marker = 0.375;
    let journey = (0..=32)
        .chain((9..32).rev())
        .chain(10..=64)
        .chain((0..64).rev());
    for phase in journey {
        let bend = f64::from(phase) / 128.;
        let edge = Line::through(&mut outer, &[[0.25, 0.], [0.25 + bend, 1.]])?;
        let division = root.divide(edge)?;
        let [left, _] = division.parts();
        let nested = left.divide(if phase % 2 == 0 {
            local
        } else {
            local.reverse()
        })?;
        let [above, below] = nested.parts();
        let world = |x: f64, y: f64| pt(1024. * x * bend.mul_add(y, 0.25), 512. * y);
        let mut projected = [Point::default(); 65];
        for (k, vertex) in (0..=64).zip(&mut projected) {
            let t = f64::from(k) / 64.;
            let y = 0.5_f64.mul_add(t, 0.25);
            *vertex = nested.edge(t)?;
            // Dyadic inputs make every reference vertex exactly representable.
            assert_eq!(*vertex, world(t, y));
            assert_eq!(*vertex, above.at(t, 1.)?);
            assert_eq!(*vertex, below.at(t, 0.)?);
            assert_eq!(nested.pick(*vertex)?, 0);
        }
        // Keep the chosen local address when reversing. Editing it is a
        // separate act, and returning to the start must preserve the edit.
        if phase == 33 {
            marker = 0.625;
        }
        let mark = nested.edge(marker)?;
        let inside = below.at(marker, 0.5)?;
        assert_near(inside, world(marker, 0.25_f64.mul_add(marker, 0.625)));
        assert_eq!(nested.pick(inside)?, 1);
        assert_near(below.local(inside)?, pt(marker, 0.5));
        let mut ink = [Knot::default(); 65];
        let line = Line::through(&mut ink, &projected)?;
        for trace in [line, line.reverse()] {
            let hit = trace.nearest(mark)?;
            assert_eq!(hit.point, mark);
            let [head, tail] = trace.split(hit.fraction)?;
            assert_eq!(head.at(1.)?.point, mark);
            assert_eq!(tail.at(0.)?.point, mark);
            assert_eq!(head.join(tail)?.at(hit.fraction)?.point, mark);
        }
        // Between vertices x(t) has quadratic coefficient 512 * bend.
        // Midpoint chord error is coefficient * step² / 4, at most 1/64 px.
        for k in 0..64 {
            let t = (f64::from(k) + 0.5) / 64.;
            let on_curve = nested.edge(t)?;
            assert!(line.nearest(on_curve)?.point.distance(on_curve) <= 1. / 64.);
        }
        if phase == 64 {
            // A refused third division leaves every prior address usable.
            assert_eq!(below.divide(line).err(), Some(Error::Crossing));
            assert_eq!(below.at(marker, 0.)?, mark);
        }
    }
    assert_eq!(marker.to_bits(), 0.625_f64.to_bits());
    Ok(())
}
