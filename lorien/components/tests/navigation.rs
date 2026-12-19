use lorien::{Area, Error, Point, Trace};
use lorien_components::{
    navigation::{
        Freedom::{Disabled, Free, Guided},
        Navigation, Stop,
    },
    passage::{
        Approach,
        Attraction::{Gentle, Late, Straight},
    },
};

#[test]
fn nested_arrival_uses_the_dock_after_resize_and_reverses() -> Result<(), Error> {
    let anchor = Point::new(0.75, 0.25);
    let unit = Point::new(1., 1.);
    let path = Approach {
        anchor,
        pointer: Point::new(0.72, 0.26),
        ratio: 0.25,
        attraction: Gentle,
    };
    let edge = Trace::<2>::through(&[[0.25, 0.], [0.25, 1.]])?;
    let stop = Stop::new(80., 0.)?;
    let mut coast = stop.land(40., 0., false)?;
    let mut push = stop.land(40., 0., false)?;
    // Resize during one approach. The landing observes both sides of the resize.
    for i in 1..=7 {
        let width = if i < 3 { 1200. } else { 390. };
        let root = Area::rect(Point::default(), width, 600.)?;
        let split = root.divide(edge.line())?;
        let [_, dock] = split.parts();
        let at = |t, p| -> Result<Point, Error> {
            let local = path.frame(unit, t)?.at(p);
            dock.at(local.x, local.y)
        };
        let time = 40. * f64::from(i);
        let t = (time / 160.).min(1.);
        let moving = i <= 4;
        let position = at(t, anchor)?;
        assert!(coast.roll(f64::from(40 - 4 * i), time, moving)?.abs() < 1e-12);
        assert_eq!(push.roll(40., time, moving)? > 0., i == 7);
        if t < 1. {
            continue;
        }
        assert_eq!(position, dock.at(0.5, 0.5)?);
        let midpoint = at(0.5, anchor)?;
        assert_eq!(at(1., Point::new(0.625, 0.125))?, dock.at(0., 0.)?);
        assert_eq!(at(1., Point::new(0.875, 0.375))?, dock.at(1., 1.)?);
        assert_eq!(at(0.5, anchor)?, midpoint);
        assert_eq!(at(0., anchor)?, dock.at(anchor.x, anchor.y)?);
    }
    let mut last = 0.;
    for attraction in [Straight, Gentle, Late] {
        let trip = Approach {
            pointer: anchor,
            attraction,
            ..path
        };
        let x = trip.frame(unit, 0.25)?.at(anchor).x;
        assert!(x > last);
        last = x;
        assert_eq!(trip.frame(unit, 1.)?.at(anchor), Point::new(0.5, 0.5));
    }
    Ok(())
}

#[test]
fn resistance_starts_after_the_dead_zone_and_never_redirects() -> Result<(), Error> {
    let stop = Stop::new(12., 0.75)?;
    for (distance, moved) in [(12., 0.), (20., 2.), (-20., -2.), (0., 0.)] {
        assert!((stop.drag(distance)? - moved).abs() < 1e-12);
    }
    let fixed = Stop::new(0., 1.)?;
    let mut push = fixed.land(10., 0., false)?;
    for i in 1..=320 {
        assert!(push.roll(50., f64::from(i) * 20., false)?.abs() < 1e-12);
    }
    assert!(push.roll(-90., 8000., false)?.abs() < 1e-12);
    assert!(fixed.drag(-900.)?.abs() < 1e-12);
    for bad in [f64::NAN, f64::INFINITY, -1.] {
        assert!(Stop::new(bad, 0.).is_err());
        assert!(Stop::new(0., bad).is_err());
    }
    assert!(Stop::new(0., 1.01).is_err());
    assert!(stop.land(0., 0., false).is_err());
    let mut flight = stop.land(15., 10., false)?;
    assert!(flight.roll(-3., 9., false).is_err());
    assert!(flight.roll(f64::NAN, 11., false).is_err());
    assert!(flight.roll(-3., 10., true)?.abs() < 1e-12);
    assert!((flight.roll(-3., 11., true)? + 0.75).abs() < 1e-12);
    Ok(())
}

#[test]
fn one_space_can_guide_entry_and_restrict_versions_to_links() {
    let app = Navigation {
        across: Free,
        depth: Free,
        time: Disabled,
    };
    let dock = Navigation {
        depth: Guided,
        ..app
    };
    let module = Navigation {
        time: Guided,
        ..dock
    };
    assert!(app.depth.allows(false));
    assert!(dock.across.allows(false));
    assert!(!dock.depth.allows(false));
    assert!(dock.depth.allows(true));
    assert!(!dock.time.allows(true));
    assert!(module.time.allows(true));
    assert!(!module.time.allows(false));
}

#[test]
fn guided_loop_has_an_independent_way_home() -> Result<(), Error> {
    let guide = Navigation {
        across: Disabled,
        depth: Guided,
        time: Disabled,
    };
    guide.check_routes(0, 0, &[], &[Some(1)])?;
    guide.check_routes(0, 1, &[0], &[Some(2)])?;
    guide.check_routes(0, 2, &[1, 0], &[Some(1)])?;
    assert_eq!(
        guide.check_routes(0, 2, &[1], &[Some(1)]),
        Err(Error::Unrelated)
    );
    assert_eq!(
        guide.check_routes(0, 1, &[0], &[Some(2), None]),
        Err(Error::Unrelated)
    );
    let locked = Navigation {
        depth: Disabled,
        ..guide
    };
    locked.check_routes(0, 2, &[1, 0], &[])?;
    assert_eq!(
        locked.check_routes(0, 2, &[1, 0], &[Some(1)]),
        Err(Error::Unrelated)
    );
    Ok(())
}

#[test]
fn decimal_landings_reach_all_four_edges_of_a_strict_dock() -> Result<(), Error> {
    let parent = Area::rect(Point::new(20., 40.), 1100., 700.)?;
    let edge = Trace::<2>::through(&[[0.3, 0.], [0.65, 1.]])?;
    let panes = parent.divide(edge.line())?;
    let [_, dock] = panes.parts();
    for ratio in [0.1, 0.2, 0.225, 0.3, 0.37, 0.6, 0.9, 1.] {
        let anchor = Point::new(0.41, 0.72);
        for attraction in [Straight, Gentle, Late] {
            let path = Approach {
                anchor,
                pointer: Point::new(0.5, 0.6),
                ratio,
                attraction,
            };
            let frame = path.frame(Point::new(1., 1.), 1.)?;
            for x in [0., 1.] {
                for y in [0., 1.] {
                    let point = Point::new(
                        ratio.mul_add(x - 0.5, anchor.x),
                        ratio.mul_add(y - 0.5, anchor.y),
                    );
                    let local = frame.at(point);
                    let landed = dock.at(local.x, local.y)?;
                    assert!(landed.distance(dock.at(x, y)?) < 1e-9);
                }
            }
        }
    }
    assert_eq!(dock.at(-f64::EPSILON, 0.5), Err(Error::Fraction));
    Ok(())
}
