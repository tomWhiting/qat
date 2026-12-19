//! The three contributors part from the same time and meet there again.
use lorien::Error;
use lorien_web::Sources;

#[test]
fn sources_begin_at_the_inspected_onset_and_end_on_one_clock() -> Result<(), Error> {
    for (w, h) in [(1., 1.), (390., 844.), (1140., 740.), (16384., 16384.)] {
        for address in [0., 0.001, 0.5, 0.99, 1.] {
            let begin = Sources::layout(w, h, address, 0.)?;
            assert!(begin.rows.iter().all(|y| (*y - h / 2.).abs() < 1e-9));
            assert!(
                w.mul_add(-0.32, address.mul_add(begin.width, begin.left))
                    .abs()
                    < 1e-9
            );
            let end = Sources::layout(w, h, address, 1.)?;
            assert!((end.left - (w * 0.1).min(46.)).abs() < 1e-9);
            assert!(end.rows[0] < end.rows[1] && end.rows[1] < end.rows[2]);
            let mut previous = begin;
            for i in 1..=100 {
                let t = f64::from(i) / 100.;
                let s = Sources::layout(w, h, address, t)?;
                assert!(s.width <= previous.width + 1e-9);
                assert!(s.rows[0] <= previous.rows[0] + 1e-9);
                assert!(s.rows[2] >= previous.rows[2] - 1e-9);
                let x = address.mul_add(s.width, s.left);
                assert!((0.0..=w).contains(&x));
                for time in [0., address, 1.] {
                    let at = time.mul_add(s.width, s.left);
                    assert!(((at - s.left) / s.width - time).abs() < 1e-12);
                }
                previous = s;
            }
            assert_eq!(Sources::layout(w, h, address, 0.)?, begin);
        }
    }
    Ok(())
}

#[test]
fn invalid_view_or_progress_is_refused() {
    for bad in [-1., 1.01, f64::INFINITY, f64::NAN] {
        assert_eq!(Sources::layout(390., 844., bad, 1.), Err(Error::Fraction));
        assert_eq!(Sources::layout(390., 844., 0., bad), Err(Error::Fraction));
    }
    for bad in [0., 16385., f64::INFINITY, f64::NAN] {
        assert_eq!(Sources::layout(bad, 844., 0., 1.), Err(Error::Coordinate));
        assert_eq!(Sources::layout(390., bad, 0., 1.), Err(Error::Coordinate));
    }
}
