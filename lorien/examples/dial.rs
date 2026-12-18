//! A single measured rim supplies the ink, the hour marks and the input.
//! Run with `just dial`. SVG is only the output of this example.
use lorien::{Error, Knot, Line, Point};
use std::f64::consts::TAU;

const CENTRE: Point = Point::new(128., 128.);

fn rim(storage: &mut [Knot]) -> Result<Line<'_>, Error> {
    Line::sample(storage, |t| {
        // Wrap the final address to close the rim exactly at twelve.
        let (sin, cos) = (TAU * (t % 1.)).sin_cos();
        Point::new(
            108.0_f64.mul_add(sin, CENTRE.x),
            (-108.0_f64).mul_add(cos, CENTRE.y),
        )
    })
}

fn stroke(a: Point, b: Point, width: u8) {
    println!(
        r#"<path d="M{} {} L{} {}" stroke-width="{width}"/>"#,
        a.x, a.y, b.x, b.y
    );
}

fn main() -> Result<(), Error> {
    let mut storage = [Knot::default(); 241];
    let face = rim(&mut storage)?.enclose()?;
    let edge = face.boundary();
    let pointer = Point::new(204., 84.);
    let selected = edge.nearest(pointer)?.point;

    println!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256">
    <title>Dial with a hand pointing to two</title>
    <g fill="none" stroke="#b2cee4" stroke-linecap="round">"##
    );
    print!(r#"<polygon points=""#);
    edge.walk(|p, _| print!("{:.3},{:.3} ", p.x, p.y));
    println!(r#"" fill="rgb(19,39,60)"/>"#);
    for i in 0..60 {
        let p = edge.at(f64::from(i) / 60.)?.point;
        let (length, width) = if i % 5 == 0 { (0.12, 3) } else { (0.04, 1) };
        stroke(
            p.toward(CENTRE, 0.06),
            p.toward(CENTRE, 0.06 + length),
            width,
        );
    }
    if face.contains(pointer, 0.)? {
        println!(r##"<g stroke="#73e8d0">"##);
        stroke(CENTRE, CENTRE.toward(selected, 0.76), 4);
        stroke(selected, selected, 10);
        stroke(CENTRE, CENTRE, 12);
        println!("</g>");
    }
    println!("</g></svg>");
    Ok(())
}

#[test]
fn same_rim_places_and_picks_the_hours() -> Result<(), Error> {
    let mut storage = [Knot::default(); 241];
    let face = rim(&mut storage)?.enclose()?;
    let edge = face.boundary();
    assert!(face.contains(CENTRE, 0.)?);
    assert!(!face.contains(Point::default(), 0.)?);
    assert_eq!(edge.at(0.)?.point, Point::new(128., 20.));
    for hour in 1..=12 {
        let p = edge.at(f64::from(hour) / 12.)?.point;
        assert!(edge.nearest(p)?.point.distance(p) < 1e-10);
    }
    assert!(
        edge.nearest(Point::new(204., 84.))?
            .point
            .distance(edge.at(2. / 12.)?.point)
            < 1.
    );
    Ok(())
}
