//! A curve caller. No study geometry or knowledge of a path's internals.
use lorien::{Area, Point, Trace};
use one_path::Path;

#[test]
fn arrange_on_an_ellipse_and_use_that_same_ellipse_for_input() {
    let curve = Path::ellipse([43., 81.], [31., 18.], 0.).expect("ellipse");
    let contours = curve.flatten(24.).expect("measure at display scale");
    assert_eq!(contours.len(), 1);
    let trace = Trace::<512>::through(&contours[0]).expect("bounded knots");
    let boundary = trace.line();
    let region = boundary.enclose().expect("closed");
    assert!(region.contains(Point::new(43., 81.), 0.).expect("centre"));
    assert!(!region.contains(Point::new(2., 81.), 0.).expect("outside"));
    for n in 0..=24 {
        let f = f64::from(n) / 24.;
        let position = boundary.at(f).expect("position").point;
        assert!(region.contains(position, 0.).expect("perimeter"));
        let picked = boundary.nearest(position).expect("pick the attachment");
        assert!(picked.point.distance(position) < 1e-10);
        let original = curve.along(f, 24.).expect("curve sample").0;
        assert!(position.distance(Point::from(original)) < 0.02);
    }
}

#[test]
fn divide_a_page_along_an_elliptical_arc() {
    let page = Area::rect(Point::default(), 1200., 800.).expect("page");
    let boundary = Path::arc([0.3, 0.5], [0.32, 0.5], -90., 90.).expect("arc");
    let contours = boundary.flatten(1024.).expect("trace");
    let trace = Trace::<512>::through(&contours[0]).expect("knots");
    let split = page.divide(trace.line()).expect("from top to bottom");
    let [first, second] = split.parts();
    let mid = split.edge(0.5).expect("middle");
    assert!((mid.x - 744.).abs() < 0.1);
    assert_eq!(first.at(1., 0.5).expect("right edge"), mid);
    assert_eq!(second.at(0., 0.5).expect("left edge"), mid);
}
