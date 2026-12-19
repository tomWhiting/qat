use lorien::{Error, Point};
use lorien_components::passage::{approach, perimeter};

#[test]
fn same_anchor_matches_a_direct_projection_on_the_way_in_and_out() -> Result<(), Error> {
    for (w, h) in [(320., 580.), (1280., 640.)] {
        let size = Point::new(w, h);
        for p in [
            Point::new(0., 0.),
            Point::new(0.44, 0.47),
            Point::new(1., 1.),
        ] {
            let ratio: f64 = 0.225;
            for t in [0., 0.25, 0.634, 1., 0.634, 0.25, 0.] {
                let frame = approach(size, p, p, ratio, t)?;
                let expected = Point::new(p.x * w, p.y * h)
                    .toward(Point::new(w / 2., h / 2.), t * t * 2.0f64.mul_add(-t, 3.));
                assert!(frame.at(p).distance(expected) < 1e-9);
                assert!(frame.local(expected).distance(p) < 1e-12);
                let edge = Point::new(p.x + ratio, p.y);
                assert!(
                    w.mul_add(ratio.powf(1. - t), -frame.at(p).distance(frame.at(edge)))
                        .abs()
                        < 1e-9
                );
            }
        }
    }
    Ok(())
}

#[test]
fn each_opening_has_one_closed_boundary() -> Result<(), Error> {
    let centre = Point::new(500., 300.);
    for k in 0..=100 {
        let t = f64::from(k) / 100.;
        let shape = perimeter(centre, Point::new(822., 541.), t)?;
        let line = shape.line();
        let boundary = line.enclose()?;
        assert!(boundary.contains(centre, 0.)?);
        assert!(!boundary.contains(Point::new(0., 300.), 0.)?);
        let mut count = 0;
        line.walk(|_, _| count += 1);
        assert!((5..=261).contains(&count));
    }
    Ok(())
}

#[test]
fn invalid_places_never_produce_a_frame() {
    let size = Point::new(1280., 720.);
    let target = Point::new(0.1, 0.75);
    for bad in [0., -1., 1.01, f64::NAN, f64::INFINITY] {
        assert!(approach(size, target, target, bad, 0.).is_err());
    }
    assert!(approach(size, Point::new(0.234, -0.1), target, 0.5, 0.).is_err());
    assert!(perimeter(target, size, f64::NAN).is_err());
    assert!(perimeter(target, Point::default(), 0.5).is_err());
}

#[test]
fn entering_occupies_the_whole_frame() -> Result<(), Error> {
    let outline = perimeter(Point::new(640., 333.), Point::new(1280., 666.), 1.)?;
    for x in [0., 1280.] {
        for y in [0., 666.] {
            let corner = Point::new(x, y);
            assert!(outline.line().enclose()?.contains(corner, 0.)?);
        }
    }
    Ok(())
}

#[test]
fn sides_and_placement_agree_within_a_quarter_pixel() -> Result<(), Error> {
    for size in [
        Point::new(1280., 666.),
        Point::new(390., 580.),
        Point::new(3840., 2160.),
    ] {
        let mid = Point::new(size.x * 0.5, size.y * 0.5);
        for p in [0., 0.1, 0.4, 0.95, 1.] {
            let outline = perimeter(mid, size, p)?;
            for i in 0..=128 {
                let v = f64::from(i) / 128.;
                let r = lorien_components::passage::span(v, p)?;
                for side in [-1., 1.] {
                    let point = Point::new(mid.x * (f64::mul_add(side, r, 1.)), size.y * v);
                    assert!(outline.line().nearest(point)?.point.distance(point) <= 0.250_001);
                }
            }
        }
    }
    assert!(matches!(
        perimeter(Point::default(), Point::new(100_000., 100_000.), 0.),
        Err(Error::Capacity)
    ));
    Ok(())
}
