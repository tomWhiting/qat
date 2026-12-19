use lorien::{Area, Error, Point, Trace};
use lorien_components::{
    Attachment,
    Detail::{Atom, Particle},
    detail,
};

#[test]
fn curved_edge_uses_the_narrowest_share_on_each_side() -> Result<(), Error> {
    let screen = Area::rect(Point::default(), 800., 600.)?;
    let edge = Trace::<3>::through(&[[0.5, 0.], [0.25, 0.5], [0.5, 1.]])?;
    let panes = screen.divide(edge.line())?;
    let [left, right] = panes.parts();
    assert_eq!(left.spans(), Point::new(200., 600.));
    assert_eq!(right.spans(), Point::new(400., 600.));
    let forms = [(Point::new(300., 300.), 2), (Point::new(200., 600.), 1)];
    assert_eq!(detail(&left, &forms)?, Atom(1));
    assert_eq!(detail(&right, &forms)?, Atom(2));
    assert_eq!(detail(&left, &forms[..1])?, Particle(left.at(0.5, 0.5)?));
    assert_eq!(detail::<u8>(&right, &[])?, Particle(right.at(0.5, 0.5)?));
    for bad in [0., -1., f64::NAN, f64::INFINITY] {
        assert_eq!(
            detail(&right, &[forms[0], (Point::new(1., bad), 0)]),
            Err(Error::Coordinate)
        );
    }
    Ok(())
}

#[test]
fn labels_on_both_sides_pick_the_same_time() -> Result<(), Error> {
    let trace = Trace::<2>::through(&[[10., 50.], [410., 50.]])?;
    let line = trace.line();
    let event = line.at(0.375)?;
    for dy in [-18., 0., 18.] {
        let label = Attachment::Turn.place(line, event.fraction, Point::new(0., dy))?;
        assert_eq!(line.nearest(label)?.point, event.point);
    }
    Ok(())
}

#[test]
fn nested_dock_uses_only_its_part_of_the_parent_edge() -> Result<(), Error> {
    let screen = Area::rect(Point::default(), 400., 600.)?;
    let cut = Trace::<2>::through(&[[0., 0.75], [1., 0.75]])?;
    for second in [false, true] {
        let x = |v: f64| if second { 1. - v } else { v };
        // The last quarter starts at width 280 and has an interior dip to 220.
        let edge =
            Trace::<4>::through(&[[x(0.1), 0.], [x(0.7), 0.75], [x(0.55), 0.875], [x(0.9), 1.]])?;
        for line in [edge.line(), edge.line().reverse()] {
            let panes = screen.divide(line)?;
            let parts = panes.parts();
            let stack = parts[usize::from(second)].divide(cut.line())?;
            let [top, bottom] = stack.parts();
            assert!(top.spans().distance(Point::new(40., 450.)) < 1e-10);
            assert!(
                bottom.spans().distance(Point::new(220., 150.)) < 1e-10,
                "{:?}",
                bottom.spans()
            );
            assert_eq!(
                detail(
                    &bottom,
                    &[
                        (Point::new(221., 100.), "mix"),
                        (Point::new(64., 64.), "ring")
                    ]
                )?,
                Atom("ring")
            );
        }
    }
    Ok(())
}

#[test]
fn nested_slices_measure_interpolated_ends_in_ancestor_coordinates() -> Result<(), Error> {
    let screen = Area::rect(Point::default(), 600., 400.)?;
    let slope = Trace::<2>::through(&[[0., 0.1], [1., 0.7]])?;
    let half = Trace::<2>::through(&[[0.5, 0.], [0.5, 1.]])?;
    let strip = screen.divide(slope.line())?;
    let [top, _] = strip.parts();
    let columns = top.divide(half.line())?;
    let [_, right] = columns.parts();
    let cells = right.divide(half.line())?;
    let [_, last] = cells.parts();
    // The last quarter starts 75% of the way along the original slope.
    let start = last.at(0., 0.)?;
    let end = last.at(0., 1.)?;
    assert!(last.spans().distance(Point::new(150., start.distance(end))) < 1e-10);
    assert_eq!(
        detail(&last, &[(Point::new(140., 210.), "track")])?,
        Atom("track")
    );
    Ok(())
}
