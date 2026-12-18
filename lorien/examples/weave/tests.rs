use super::*;

fn frame() -> Result<Area<'static>, Error> {
    Area::rect(Point::default(), 1024., 640.)
}

#[test]
fn moving_a_junction_leaves_its_route_and_unrelated_fields_still() -> Result<(), Error> {
    let page = frame()?;
    let mut before = [[[0.; 2]; N]; 7];
    let mut after = before;
    draw(&page, [0.62, 0.58, 0.54], &mut before)?;
    draw(&page, [0.62, 0.58, 0.29], &mut after)?;
    for i in [0, 1, 3, 4] {
        assert!(before[i] == after[i], "fork edit moved stroke {i}");
    }
    for i in [2, 5, 6] {
        assert_ne!(before[i][N / 2], after[i][N / 2]);
    }
    draw(&page, [0.62, 0.24, 0.54], &mut after)?;
    for i in [0, 3] {
        assert!(before[i] == after[i], "branch edit moved stroke {i}");
    }
    Ok(())
}

#[test]
fn every_point_projects_back_to_its_own_address() -> Result<(), Error> {
    for (w, h) in [(900., 700.), (272., 460.), (1600., 430.)] {
        let page = Area::rect(Point::default(), w, h)?;
        let mut strokes = [[[0.; 2]; N]; 7];
        for bend in [0.32, 0.62, 0.78] {
            for branch in [0.2, 0.58, 0.83] {
                for fork in [0.23, 0.54, 0.71] {
                    let positions = [bend, branch, fork];
                    draw(&page, positions, &mut strokes)?;
                    for (i, point) in
                        (0..3u32).zip([strokes[0][0], strokes[1][N - 1], strokes[2][0]])
                    {
                        let actual = drag(&page, positions, i, point.into())?;
                        let expected = positions[i as usize];
                        assert!(
                            (actual - expected).abs() < 1e-12,
                            "{positions:?} point {i} recovered {actual}"
                        );
                    }
                }
            }
        }
    }
    Ok(())
}

#[test]
fn dragging_across_the_middle_knot_survives_pointer_rounding() -> Result<(), Error> {
    let page = Area::rect(Point::default(), 272., 216.)?;
    let positions = [0.32, 0.56, 0.71];
    let middle = weave(&page, positions, |[_, branch, _], _| branch.edge(0.5))?;
    for x in [middle.x.next_down(), middle.x, middle.x.next_up()] {
        for y in [middle.y.next_down(), middle.y, middle.y.next_up()] {
            let actual = drag(&page, positions, 2, Point::new(x, y))?;
            assert!((actual - 0.5).abs() < 0.0001);
        }
    }
    Ok(())
}

#[test]
fn edited_fork_stays_in_its_parent_through_a_bend_and_return() -> Result<(), Error> {
    let page = frame()?;
    let mut ink = [[[0.; 2]; N]; 7];
    let mut original = ink;
    let branch = 0.625;
    let fork = 0.375;
    draw(&page, [0.62, branch, fork], &mut original)?;
    for bend in [0.59, 0.46, 0.32, 0.51, 0.78, 0.62] {
        let positions = [bend, branch, fork];
        draw(&page, positions, &mut ink)?;
        // Direct projection, independent of Area and Line. Interpolate
        // only the two actual spine knots bracketing each junction.
        let expected = |x: f64| {
            let y = x.mul_add(branch - 0.31, 0.31);
            let s = y * 64.;
            let width =
                |t: f64| 0.12_f64.mul_add((TAU * t).sin(), 0.55_f64.mul_add(t, bend * (1. - t)));
            let a = width(s.floor() / 64.);
            let b = width(s.ceil() / 64.);
            Point::new(
                1024. * x * (b.mul_add(s.fract(), a * (1. - s.fract()))),
                640. * y,
            )
        };
        assert!(expected(1.).distance(ink[1][N - 1].into()) < 1e-9);
        assert!(expected(fork).distance(ink[2][0].into()) < 1e-9);
        weave(&page, positions, |[a, b, c], areas| {
            assert_eq!(a.edge(branch)?, b.edge(1.)?);
            assert_eq!(b.edge(fork)?, c.edge(0.)?);
            for area in areas {
                let local = Point::new(0.21, 0.73);
                let p = area.at(local.x, local.y)?;
                assert!(area.local(p)?.distance(local) < 1e-12);
            }
            Ok(())
        })?;
    }
    assert_eq!(original, ink);
    Ok(())
}

#[test]
fn invalid_frames_never_publish_a_buffer_and_a_good_frame_can_follow() -> Result<(), Error> {
    let page = frame()?;
    let mut short = [[[0.; 2]; N]; 6];
    assert_eq!(
        draw(&page, [0.62, 0.58, 0.54], &mut short),
        Err(Error::Capacity)
    );
    for (w, a, b, c) in [
        (0., 0.6, 0.5, 0.4),
        (20., f64::NAN, 0.5, 0.4),
        (20., 0.6, 1., 0.4),
        (20., 0.6, 0.5, -0.1),
    ] {
        assert!(bridge::weave_draw(w, 480., a, b, c).is_null());
    }
    assert!(bridge::weave_place(720., 480., 0.6, 0.5, 0.4, 3, 10., 20.) < 0.);
    assert!(!bridge::weave_draw(720., 480., 0.6, 0.5, 0.4).is_null());
    Ok(())
}
