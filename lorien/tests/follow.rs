use lorien::{Error, Frame, Knot, Line, Point};

const fn pt(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn same(a: Point, b: Point) {
    assert!(a.distance(b) < 1e-10, "{a:?} ≠ {b:?}");
}

#[test]
fn one_measure_survives_arbitrary_cuts_and_reversal() -> Result<(), Error> {
    let mut buf = [Knot::default(); 5];
    let line = Line::through(
        &mut buf,
        &[pt(0., 0.), pt(3., 0.), pt(3., 0.), pt(3., 4.), pt(6., 4.)],
    )?;
    assert_eq!(line.length().to_bits(), 10.0_f64.to_bits());
    let forward = line.at(0.3)?;
    same(forward.point, pt(3., 0.));
    same(forward.direction, pt(0., 1.));
    let back = line.reverse().at(0.7)?;
    same(back.point, pt(3., 0.));
    same(back.direction, pt(-1., 0.));
    for trace in [line, line.reverse()] {
        for t in [0., 0.003, 0.3, 0.43, 0.7, 0.91, 1.] {
            let [first, rest] = trace.split(t)?;
            let [middle, last] = rest.split(0.72)?;
            let restored = first.join(middle)?.join(last)?;
            assert_eq!(first.at(1.)?.point, middle.at(0.)?.point);
            assert_eq!(middle.at(1.)?.point, last.at(0.)?.point);
            assert!((first.length() + middle.length() + last.length() - 10.).abs() < 1e-12);
            for i in 0..=100 {
                let f = f64::from(i) * 0.01;
                assert_eq!(trace.at(f)?.point, restored.at(f)?.point);
                same(first.at(f)?.point, trace.at(t * f)?.point);
                same(
                    rest.at(f)?.point,
                    trace.at(f64::mul_add(1. - t, f, t))?.point,
                );
            }
        }
    }
    let [a, b] = line.split(0.2)?;
    let mut another = [Knot::default(); 2];
    let other = Line::through(&mut another, &[pt(2., 0.), pt(3., 0.)])?;
    for unrelated in [a, b.reverse(), a.reverse(), other] {
        assert_eq!(a.join(unrelated).err(), Some(Error::Unrelated));
    }
    let mid = b.split(0.625)?[0];
    same(mid.nearest(pt(5., 6.))?.point, pt(3., 4.));
    same(mid.reverse().nearest(pt(-1., 0.))?.point, pt(2., 0.));
    Ok(())
}

#[test]
fn point_and_closed_boundary_are_independently_useful() -> Result<(), Error> {
    let mut buf = [Knot::default(); 6];
    let zero = Line::sample(&mut buf, |_| pt(10., 20.))?;
    assert_eq!(zero.at(0.8)?.direction, Point::default());
    same(zero.nearest(pt(90., 20.))?.point, pt(10., 20.));
    assert!(zero.enclose()?.contains(pt(10., 20.), 0.)?);
    let perimeter = Line::through(
        &mut buf,
        &[
            pt(0., 0.),
            pt(4., 0.),
            pt(4., 4.),
            pt(2., 2.),
            pt(0., 4.),
            pt(0., 0.),
        ],
    )?;
    let outline = perimeter.enclose()?;
    assert!((outline.signed_area() - 12.).abs() < 1e-12);
    assert!((perimeter.reverse().enclose()?.signed_area() + 12.).abs() < 1e-12);
    assert!(outline.contains(pt(2., 1.), 0.)?);
    assert!(!outline.contains(pt(2., 3.), 0.)?);
    assert!(outline.contains(pt(2., 2.), 0.)?);
    assert!(outline.contains(pt(4.01, 2.), 0.02)?);
    assert_eq!(
        outline.boundary().split(0.5)?[0].enclose().err(),
        Some(Error::Open)
    );
    assert_eq!(outline.contains(pt(0., 0.), -1.), Err(Error::Coordinate));
    Ok(())
}

#[test]
fn transform_composition_includes_reflection() -> Result<(), Error> {
    let outer = Frame::new(pt(37., 89.), pt(42., 3.), pt(4., -20.))?;
    let inner = Frame::new(pt(-10., 2.), pt(0.2, 0.1), pt(0.5, 0.9))?;
    let both = outer.place(inner)?;
    for p in [pt(1., 0.), pt(0., 1.), pt(0.1, 0.9), pt(32., -4.)] {
        same(outer.at(inner.at(p)), both.at(p));
        same(both.local(both.at(p)), p);
    }
    Ok(())
}

#[test]
fn reject_bad_inputs_before_a_pose_can_use_them() -> Result<(), Error> {
    let mut buf = [Knot::default(); 3];
    let origin = Point::default();
    assert_eq!(
        Line::through(&mut buf, &[] as &[Point]).err(),
        Some(Error::Capacity)
    );
    assert_eq!(
        Line::through(&mut buf, &[origin; 4]).err(),
        Some(Error::Capacity)
    );
    assert_eq!(
        Line::through(&mut buf, &[pt(1e12, 0.), origin, pt(1e-9, 0.)]).err(),
        Some(Error::Precision)
    );
    assert_eq!(
        Frame::new(origin, pt(1., 0.), pt(1., 1e-19)).err(),
        Some(Error::Precision)
    );
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 1e13] {
        assert_eq!(
            Line::sample(&mut buf, |_| pt(1., bad)).err(),
            Some(Error::Coordinate)
        );
        assert_eq!(
            Frame::new(pt(bad, 1.), origin, origin).err(),
            Some(Error::Coordinate)
        );
    }
    let line = Line::sample(&mut buf, |t| pt(1., t))?;
    for bad in [f64::NAN, -1e-10, 1.0001, f64::INFINITY] {
        assert_eq!(line.split(bad).err(), Some(Error::Fraction));
        assert_eq!(line.at(bad).err(), Some(Error::Fraction));
    }
    Ok(())
}

#[test]
fn ordered_placement_agrees_exactly_with_individual_queries() -> Result<(), Error> {
    let mut buf = [Knot::default(); 129];
    for amplitude in [0., 1., 2500.] {
        let arc = Line::sample(&mut buf, |t| {
            pt((t * 13.).cos() * amplitude, (t * 8.).sin() * amplitude)
        })?;
        let [first, last] = arc.split(0.374)?;
        for span in [
            arc,
            first,
            last,
            last.reverse(),
            arc.reverse(),
            first.split(0.)?[0],
        ] {
            let mut positions = [Point::default(); 257];
            for n in [0_u16, 1, 2, 3, 16, 129, 191, 257] {
                span.distribute(&mut positions[..usize::from(n)])?;
                let denom = f64::from(n.saturating_sub(1).max(1));
                for index in 0..n {
                    assert_eq!(
                        positions[usize::from(index)],
                        span.at(f64::from(index) / denom)?.point
                    );
                }
            }
        }
    }
    Ok(())
}

#[test]
fn a_boundary_recognises_every_own_sample() -> Result<(), Error> {
    let points = [
        pt(-40.1, 80.17),
        pt(4.5, -0.42),
        pt(0.333, 24.),
        pt(11.2, 70.),
        pt(-40.1, 80.17),
    ];
    let trace = lorien::Trace::<5>::through(&points)?;
    for edge in [trace.line(), trace.line().reverse()] {
        let region = edge.enclose()?;
        for i in 0..=997 {
            let p = edge.at(f64::from(i) / 997.)?.point;
            assert!(
                region.contains(p, 0.)?,
                "lost point {i} on its own boundary"
            );
        }
    }
    Ok(())
}

#[test]
#[expect(
    clippy::disallowed_macros,
    reason = "Two heap slices straddle the hard 65535-point limit without consuming the test thread stack."
)]
fn one_too_many_is_a_refusal_before_writing() -> Result<(), Error> {
    let mut storage = vec![Knot::default(); 65536];
    let mut points = vec![pt(123., 456.); 65536];
    assert_eq!(
        Line::sample(&mut storage, |_| panic!(
            "length must be checked before evaluation"
        ))
        .err(),
        Some(Error::Capacity)
    );
    assert_eq!(
        Line::through(&mut storage, &points).err(),
        Some(Error::Capacity)
    );
    let line = Line::sample(&mut storage[..65535], |t| pt(1., t))?;
    assert_eq!(line.distribute(&mut points), Err(Error::Capacity));
    assert!(points.iter().all(|&p| p == pt(123., 456.)));
    line.distribute(&mut points[..65535])?;
    assert_eq!(points[65534], pt(1., 1.));
    Ok(())
}

#[test]
fn input_on_a_cut_stays_on_that_cut_as_the_route_bends() -> Result<(), Error> {
    // A pointer sweep on the middle of a measured route. Compare the answer
    // to an independent dense sampling bound. The nearest grid point can
    // be at most half a grid interval farther away than the true minimum.
    let mut knots = [Knot::default(); 97];
    let mut grid = [Point::default(); 257];
    for phase in 0..=12 {
        let bend = f64::from(phase) / 12.;
        let path = Line::sample(&mut knots, |s| {
            let angle = s * std::f64::consts::TAU;
            pt(100. * s, 0.).toward(pt(35. * angle.cos(), 35. * angle.sin()), bend)
        })?;
        let middle = path.split(0.13)?[1].split(0.83)?[0];
        for (span, reversed) in [(middle, false), (middle.reverse(), true)] {
            span.distribute(&mut grid)?;
            for ix in -5..=10 {
                for iy in -5..=5 {
                    let q = pt(10. * f64::from(ix), 10. * f64::from(iy));
                    let best = span.nearest(q)?;
                    let direct = grid
                        .iter()
                        .map(|&p| q.distance(p))
                        .fold(f64::INFINITY, f64::min);
                    let actual = q.distance(best.point);
                    assert!(actual <= direct + 1e-10);
                    assert!(direct - actual <= span.length() / 512. + 1e-10);
                    assert_eq!(span.at(best.fraction)?.point, best.point);
                    let forward = if reversed {
                        1. - best.fraction
                    } else {
                        best.fraction
                    };
                    same(
                        path.at(f64::mul_add(0.87 * 0.83, forward, 0.13))?.point,
                        best.point,
                    );
                }
            }
        }
    }
    Ok(())
}

#[test]
fn an_interior_cut_must_leave_two_traversable_spans() -> Result<(), Error> {
    // A tiny final part after a long route. The final two length addresses
    // are consecutive floating-point numbers, so no address lies between.
    let mut buf = [Knot::default(); 3];
    let run = 1024.0_f64;
    let step = run.next_up() - run;
    let path = Line::through(&mut buf, &[[run, 0.], [0., 0.], [0., step]])?;
    let [head, tip] = path.split(run / path.length())?;
    assert_eq!(tip.at(0.)?.point, pt(0., 0.));
    assert_eq!(tip.at(1.)?.point, pt(0., step));
    for span in [tip, tip.reverse()] {
        assert_eq!(span.split(0.5).err(), Some(Error::Precision));
        assert_eq!(
            span.nearest(pt(0., step * 0.5)).err(),
            Some(Error::Precision)
        );
        for t in [0., 1.] {
            let [a, b] = span.split(t)?;
            assert_eq!(a.join(b)?.at(1.)?.point, span.at(1.)?.point);
        }
    }
    assert_eq!(head.join(tip)?.at(1.)?.point, path.at(1.)?.point);
    let point = tip.split(0.)?[0];
    assert_eq!(point.split(0.5)?[1].at(0.)?.point, pt(0., 0.));
    Ok(())
}

#[test]
fn moving_a_strip_sideways_does_not_expand_its_hit_area() -> Result<(), Error> {
    let mut buf = [Knot::default(); 5];
    for offset in [0., 9e11, -9e11] {
        for swap in [false, true] {
            let at = |x, y| {
                if swap {
                    pt(y, offset + x)
                } else {
                    pt(offset + x, y)
                }
            };
            let rim = Line::through(
                &mut buf,
                &[
                    at(0., 0.),
                    at(8., 0.),
                    at(8., 0.001),
                    at(0., 0.001),
                    at(0., 0.),
                ],
            )?;
            for edge in [rim, rim.reverse()] {
                let strip = edge.enclose()?;
                assert!(strip.contains(at(4., 0.0005), 0.)?);
                assert!(strip.contains(at(4., 0.001), 0.)?);
                for y in [-0.001, 0.002] {
                    assert!(
                        !strip.contains(at(4., y), 0.)?,
                        "false hit at {offset}, {y}"
                    );
                    assert!(!strip.contains(at(4., y), 0.0009)?);
                    assert!(strip.contains(at(4., y), 0.0011)?);
                }
            }
        }
    }
    Ok(())
}

#[test]
fn a_sloping_strip_keeps_its_own_edge_without_claiming_its_neighbour() -> Result<(), Error> {
    let mut buf = [Knot::default(); 5];
    let offset = 9e11;
    let edge = Line::through(
        &mut buf,
        &[
            [offset, 0.],
            [offset + 8., 0.125],
            [offset + 8., 0.126],
            [offset, 0.001],
            [offset, 0.],
        ],
    )?;
    for line in [edge, edge.reverse()] {
        let strip = line.enclose()?;
        for i in 0..=257 {
            let p = line.at(f64::from(i) / 257.)?.point;
            assert!(strip.contains(p, 0.)?, "lost {p:?}");
        }
        assert!(!strip.contains(pt(offset + 4., 0.0615), 0.)?);
    }
    Ok(())
}

#[test]
fn a_retraced_route_picks_the_first_pass_in_either_direction() -> Result<(), Error> {
    let mut buf = [Knot::default(); 3];
    let route = Line::through(&mut buf, &[[1., 0.], [0., 0.], [1., 0.]])?;
    for line in [route, route.reverse()] {
        for x in [0.1, 0.2, 0.3, 0.9] {
            let pickup = line.nearest(pt(x, 0.))?;
            assert!(
                pickup.fraction < 0.5,
                "picked the return at {x}: {pickup:?}"
            );
            same(pickup.point, pt(x, 0.));
            same(pickup.direction, pt(-1., 0.));
        }
    }
    Ok(())
}

#[test]
fn a_close_but_distinct_return_can_still_win() -> Result<(), Error> {
    let mut buf = [Knot::default(); 4];
    let gap = 1e-10;
    let line = Line::through(&mut buf, &[[1., 0.], [0., 0.], [0., gap], [1., gap]])?;
    for (route, y) in [(line, gap), (line.reverse(), 0.)] {
        let hit = route.nearest(pt(0.25, y))?;
        assert!(hit.fraction > 0.5);
        assert_eq!(hit.direction, pt(1., 0.));
    }
    Ok(())
}

#[test]
fn an_outline_tolerance_keeps_round_corners() -> Result<(), Error> {
    let mut buf = [Knot::default(); 5];
    let outline = Line::through(
        &mut buf,
        &[[0., 0.], [1., 0.], [1., 1.], [0., 1.], [0., 0.]],
    )?
    .enclose()?;
    assert!(!outline.contains(pt(1.08, 1.08), 0.1)?);
    assert!(outline.contains(pt(1.06, 1.08), 0.1)?);
    Ok(())
}

#[test]
fn adding_a_radius_never_loses_a_corner_hit() -> Result<(), Error> {
    let base = 9e11;
    let mut buf = [Knot::default(); 5];
    let at = |x, y| pt(base + x, base + y);
    let outline = Line::through(
        &mut buf,
        &[at(0., 0.), at(1., 0.), at(1., 1.), at(0., 1.), at(0., 0.)],
    )?
    .enclose()?;
    let corner = at(-0.002, -0.002);
    let mut hit = false;
    for tolerance in [0., 1e-6, 1e-4, 1e-3, 0.01] {
        let now = outline.contains(corner, tolerance)?;
        assert!(
            !hit || now,
            "lost corner when increasing tolerance to {tolerance}"
        );
        hit = now;
    }
    assert!(hit);
    Ok(())
}

#[test]
fn picking_just_before_a_corner_cannot_change_direction() -> Result<(), Error> {
    let mut buf = [Knot::default(); 3];
    let line = Line::through(&mut buf, &[[-6., 0.], [5., 0.], [5., 5.]])?;
    let corner = 11.0_f64 / 16.;
    for f in [
        corner.next_down().next_down(),
        corner.next_down(),
        corner,
        corner.next_up(),
    ] {
        let mark = line.at(f)?;
        let picked = line.nearest(mark.point)?;
        assert_eq!(picked.point, mark.point);
        assert_eq!(picked.direction, mark.direction);
    }
    let too_close = pt(-1e-15, 0.);
    let mut scratch = [Knot::default(); 2];
    let rail = Line::through(&mut scratch, &[[-100., 0.], [0., 0.]])?;
    for span in [rail, rail.reverse()] {
        assert_eq!(span.nearest(too_close).err(), Some(Error::Precision));
        assert_eq!(span.nearest(pt(0., 0.))?.point, pt(0., 0.));
        assert_eq!(span.nearest(pt(1., 0.))?.point, pt(0., 0.));
    }
    Ok(())
}

#[test]
fn projection_must_never_alias_a_different_corner() -> Result<(), Error> {
    let r = 8e11_f64;
    let step = r.next_up() - r;
    let mut buf = [Knot::default(); 4];
    for gap in [step, 8. * step, 16. * step] {
        let a = pt(r, 0.);
        let b = pt(r, gap);
        let line = Line::through(&mut buf, &[pt(0., 0.), a, b, pt(100_000_000_001., gap)])?;
        let halfway = pt(r, gap * 0.5);
        if gap < 2. * step {
            assert_eq!(line.nearest(a)?.point, a);
            assert_eq!(line.nearest(b).err(), Some(Error::Precision));
        }
        // At eight steps the two nearest fractions land three and five
        // steps along the edge. At sixteen the midpoint is addressable.
        if gap < 16. * step {
            assert_eq!(line.nearest(halfway).err(), Some(Error::Precision));
        } else {
            assert_eq!(line.nearest(halfway)?.point, halfway);
        }
        for span in [line, line.reverse()] {
            for p in [a, b] {
                match span.nearest(p) {
                    Err(Error::Precision) if gap < 2. * step => {}
                    result => {
                        let hit = result?;
                        assert_eq!(hit.point, p);
                        assert_eq!(span.at(hit.fraction)?.point, p);
                    }
                }
            }
        }
        // Even if a fraction cannot distinguish the corners, traversal must.
        let mut vertices = [Point::default(); 4];
        let mut n = 0;
        line.walk(|p, _| {
            vertices[n] = p;
            n += 1;
        });
        assert_eq!(&vertices[1..3], &[a, b]);
    }
    Ok(())
}

#[test]
fn a_point_on_the_route_beats_a_nearby_parallel_return() -> Result<(), Error> {
    let g = 2_f64.powi(-56);
    let mut buf = [Knot::default(); 5];
    let line = Line::through(&mut buf, &[[-1., 0.], [1., 0.], [1., 1.], [0., g], [1., g]])?;
    for (span, first, last) in [(line, 0., g), (line.reverse(), g, 0.)] {
        for x in [0.1, 0.2, 0.3] {
            assert!(span.nearest(pt(x, first))?.fraction < 0.5);
            assert!(span.nearest(pt(x, last))?.fraction > 0.5);
        }
    }
    Ok(())
}

#[test]
fn a_diagonal_strip_keeps_its_width_across_translations() -> Result<(), Error> {
    let mut buf = [Knot::default(); 5];
    for shift in [0., 9e11, -9e11] {
        for swap in [false, true] {
            let at = |x, y| {
                if swap {
                    pt(y, shift + x)
                } else {
                    pt(shift + x, y)
                }
            };
            let line = Line::through(
                &mut buf,
                &[
                    at(0., 0.),
                    at(8., 8.),
                    at(8., 8.001),
                    at(0., 0.001),
                    at(0., 0.),
                ],
            )?;
            for edge in [line, line.reverse()] {
                let strip = edge.enclose()?;
                assert!(strip.contains(at(4., 4.0005), 0.)?);
                for y in [3.999, 4.002] {
                    assert!(!strip.contains(at(4., y), 0.)?, "shift {shift}, y {y}");
                    assert!(!strip.contains(at(4., y), 0.0006)?);
                    assert!(strip.contains(at(4., y), 0.0008)?);
                }
                for i in 0..=997 {
                    let p = edge.at(f64::from(i) / 997.)?.point;
                    assert!(strip.contains(p, 0.)?, "lost own sample {p:?}");
                }
            }
        }
    }
    Ok(())
}

#[test]
fn product_rounding_cannot_give_a_flat_triangle_area() -> Result<(), Error> {
    let a = 100_000_001.;
    let b = 99_999_999.;
    let mut buf = [Knot::default(); 4];
    for height in [0., 1.] {
        let line = Line::through(&mut buf, &[[0., 0.], [a, a], [b, b + height], [0., 0.]])?;
        for (span, sign) in [(line, 1.), (line.reverse(), -1.)] {
            let area = span.enclose()?.signed_area();
            let expected = sign * a * height * 0.5;
            assert!((area - expected).abs() < f64::EPSILON, "{area}");
        }
    }
    Ok(())
}

#[test]
fn nearest_can_distinguish_endpoints_even_when_squares_underflow() -> Result<(), Error> {
    let gap = 1e-200;
    let mut buf = [Knot::default(); 4];
    let tiny = Line::through(&mut buf, &[[0., 0.], [2_f64.powi(-460), 0.]])?;
    let sample = tiny.at(2_f64.powi(-210))?;
    assert_eq!(tiny.nearest(sample.point)?.point, sample.point);
    assert_eq!(
        tiny.reverse().nearest(sample.point).err(),
        Some(Error::Precision)
    );
    let line = Line::through(
        &mut buf,
        &[[0., 2. * gap], [1., 2. * gap], [1., 1.], [0., gap]],
    )?;
    for span in [line, line.reverse()] {
        assert_eq!(span.nearest(Point::default())?.point, pt(0., gap));
    }
    Ok(())
}
