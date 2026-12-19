use lorien::{Error, Point, Trace};
use lorien_components::Attachment::{Bend, Carry, Turn};

#[test]
fn cross_a_corner_without_moving_the_anchor() -> Result<(), Error> {
    let route = Trace::<3>::through(&[[0., 0.], [0., 6.], [4., 6.]])?;
    let line = route.line();
    let tail = Point::new(3., 1.);
    // Start two units below the corner. Carry stays horizontal, Turn
    // continues upright past it, Bend follows the corner for the last unit.
    for (how, expected) in [(Carry, [3., 5.]), (Turn, [-1., 7.]), (Bend, [1., 7.])] {
        assert_eq!(how.place(line, 0.4, Point::default())?, Point::new(0., 4.));
        assert!(how.place(line, 0.4, tail)?.distance(expected.into()) < 1e-12);
    }
    Ok(())
}

#[test]
fn agree_on_a_straight_route_and_follow_traversal_on_return() -> Result<(), Error> {
    let route = Trace::<2>::through(&[[0., 0.], [16., 0.]])?;
    let line = route.line();
    let p = Point::new(2., 1.);
    for how in [Carry, Turn, Bend] {
        assert_eq!(how.place(line, 0.5, p)?, Point::new(10., 1.));
    }
    assert_eq!(Carry.place(line.reverse(), 0.5, p)?, Point::new(10., 1.));
    for how in [Turn, Bend] {
        assert_eq!(how.place(line.reverse(), 0.5, p)?, Point::new(6., -1.));
    }
    Ok(())
}

#[test]
fn refuse_undefined_bearings_and_off_route_offsets() -> Result<(), Error> {
    let dot = Trace::<1>::through(&[[7., 8.]])?;
    let p = Point::new(2., 0.);
    assert_eq!(Carry.place(dot.line(), 0., p)?, Point::new(9., 8.));
    for how in [Turn, Bend] {
        assert_eq!(how.place(dot.line(), 0., p), Err(Error::Precision));
    }
    let line = Trace::<2>::through(&[[0., 0.], [8., 0.]])?;
    assert_eq!(Bend.place(line.line(), 1., p), Err(Error::Fraction));
    for how in [Carry, Turn, Bend] {
        assert_eq!(
            how.place(line.line(), 1.01, Point::default()),
            Err(Error::Fraction)
        );
        assert_eq!(
            how.place(line.line(), 0.5, Point::new(f64::NAN, 1.)),
            Err(Error::Coordinate)
        );
    }
    Ok(())
}

#[test]
fn query_the_source_direction_where_the_offset_actually_lands() -> Result<(), Error> {
    let route = Trace::<2>::through(&[[0., 0.], [8., 0.]])?;
    let line = route.line();
    let p = Point::new(2., 1.);
    let tip = Bend.place_with(line, 0.5, p, |hit| {
        assert_eq!(hit.point, Point::new(6., 0.));
        Point::new(0., 3.)
    })?;
    assert_eq!(tip, Point::new(5., 0.));
    assert_eq!(
        Turn.place_with(line, 0.5, p, |_| Point::default()),
        Err(Error::Precision)
    );
    assert_eq!(
        Carry.place_with(line, 0.5, p, |_| unreachable!())?,
        Point::new(6., 1.)
    );
    Ok(())
}

#[test]
fn no_silent_shortening_on_bad_input() -> Result<(), Error> {
    let trace = Trace::<2>::through(&[[0., 0.], [8., 0.]])?;
    let line = trace.line();
    assert_eq!(
        Bend.place(line, 0.5, Point::new(f64::MIN_POSITIVE, 0.)),
        Err(Error::Precision)
    );
    for (x, y) in [(0., 0.), (f64::NAN, 1.), (1., f64::INFINITY)] {
        assert_eq!(
            Bend.place_with(line, 0.5, Point::new(-1., 1.), |_| Point::new(x, y)),
            Err(Error::Precision)
        );
    }
    assert_eq!(
        Carry.place(line, 1., Point::new(1e12, 0.)),
        Err(Error::Coordinate)
    );
    Ok(())
}
