use lorien::{Area, Axis, Error, Frame, Point, Trace};
use lorien_components::Rows;

#[test]
fn picking_uses_the_same_bent_space_as_placement() -> Result<(), Error> {
    let sheet = Area::rect(Point::new(20., 16.), 990., 650.)?;
    let line = Trace::<4>::through(&[[0., 0.3], [0.14, 0.95], [0.8, 0.04], [1., 0.7]])?;
    let split = sheet.divide(line.line())?;
    for area in split.parts() {
        for count in [1, 2, 3, 19, 63] {
            let rows = Rows::new(&area, count)?;
            for index in 0..count {
                for u in [0., 0.14, 0.5, 0.8, 1.] {
                    let p = rows.at(index, u)?;
                    assert_eq!(rows.pick(p), Ok(index));
                    let centre = f64::from(2 * u16::try_from(index).expect("small") + 1)
                        / f64::from(2 * u16::try_from(count).expect("small"));
                    assert!(p.distance(area.at(u, centre)?) < 1e-10);
                }
            }
        }
    }
    Ok(())
}

#[test]
fn turned_rows_assign_ties_to_the_first_row() -> Result<(), Error> {
    let sheet = Area::Root(Frame::new(
        Point::new(128., 0.),
        Point::new(0., 64.),
        Point::new(-128., 0.),
    )?);
    let rows = Rows::new(&sheet, 4)?;
    for (x, expected) in [
        (128., 0),
        (96.01, 0),
        (96., 0),
        (95.99, 1),
        (32., 2),
        (0., 3),
    ] {
        assert_eq!(rows.pick(Point::new(x, 32.)), Ok(expected));
    }
    assert_eq!(rows.pick(Point::new(-1., 32.)), Err(Error::Outside));
    assert_eq!(rows.pick(Point::new(f64::NAN, 32.)), Err(Error::Coordinate));
    assert_eq!(rows.at(4, 0.), Err(Error::Outside));
    assert_eq!(rows.at(3, f64::INFINITY), Err(Error::Fraction));
    Ok(())
}

#[test]
fn budget_and_empty_pages_are_explicit() -> Result<(), Error> {
    let area = Area::rect(Point::default(), 320., 400.)?;
    let empty = Rows::new(&area, 0)?;
    assert_eq!(empty.pick(Point::default()), Err(Error::Outside));
    assert_eq!(empty.at(0, 0.), Err(Error::Outside));
    assert!(matches!(Rows::new(&area, 65536), Err(Error::Capacity)));
    let full = Rows::new(&area, 65535)?;
    for row in [0, 1, 32767, 65534] {
        assert_eq!(full.pick(full.at(row, 0.5)?), Ok(row));
    }
    Ok(())
}

#[test]
fn a_rounded_product_cannot_choose_the_neighbour() -> Result<(), Error> {
    let sheet = Area::rect(Point::default(), 1., 1.)?;
    for n in [22_u16, 3, 601, u16::MAX] {
        let rows = Rows::new(&sheet, usize::from(n))?;
        for i in 1..n {
            let y = f64::from(i) / f64::from(n) + sheet.boundary_tolerance(Axis::Down);
            for (v, expected) in [(y.next_down(), i - 1), (y, i - 1), (y.next_up(), i)] {
                assert_eq!(
                    rows.pick(Point::new(0., v)),
                    Ok(usize::from(expected)),
                    "{i}/{n} at {v}"
                );
            }
        }
    }
    Ok(())
}

#[test]
fn two_rows_agree_with_a_horizontal_division_on_the_shared_line() -> Result<(), Error> {
    let rotated = Area::Root(Frame::new(
        Point::new(90_000., 200.),
        Point::new(0., 240.),
        Point::new(-100., 18.),
    )?);
    let page = Area::rect(Point::default(), 800., 600.)?;
    let curve = Trace::<3>::through(&[[0., 0.1], [0.5, 0.75], [1., 0.3]])?;
    let division = page.divide(curve.line())?;
    let [upper, lower] = division.parts();
    let line = Trace::<2>::through(&[[0., 0.5], [1., 0.5]])?;
    for area in [&page, &rotated, &upper, &lower] {
        let split = area.divide(line.line())?;
        let rows = Rows::new(area, 2)?;
        for i in 0..=100 {
            let u = f64::from(i) / 100.;
            for p in [
                split.edge(u)?,
                area.at(u, 0.5 - 1e-8)?,
                area.at(u, 0.5 + 1e-8)?,
            ] {
                assert_eq!(rows.pick(p)?, split.pick(p)?);
            }
        }
    }
    Ok(())
}
