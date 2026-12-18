use one_path::{Path, Result};

#[test]
fn arbitrary_queries_match_scalar_including_contour_seams() -> Result<()> {
    let line = Path::line([0., 0.], [1., 0.])?;
    let dot = Path::point([9., 2.], 2.)?;
    let fractions = [1., 0.5, 0., 0.50000001, 0.1, 0.5, 0.499999, 0.99];
    for path in [
        line.clone(),
        dot.clone(),
        Path::circle([1., 1.], 70., 90.)?,
        line.holes(&[dot.clone(), Path::line([2., 2.], [2., 3.])?])?,
        dot.holes(std::slice::from_ref(&dot))?,
        Path::path(&[[3., 2.], [3., 2.], [1., 2.], [4., 1.]], true)?,
    ] {
        for zoom in [0.1, 1., 1000.] {
            let mut out = [0.; 32];
            path.along_into(&fractions, zoom, &mut out)?;
            for (&t, v) in fractions.iter().zip(out.as_chunks::<4>().0) {
                let ([x, y], [u, w], _) = path.along(t, zoom)?;
                assert_eq!(*v, [x, y, u, w]);
            }
        }
    }
    Ok(())
}
#[test]
fn rejects_before_writing() -> Result<()> {
    let p = Path::circle([0., 0.], 1., 0.)?;
    let mut out = [7.; 8];
    p.along_into(&[], 1., &mut [])?;
    for bad in [1.1, -0.1, f64::NAN, f64::INFINITY] {
        assert!(p.along_into(&[0., bad], 1., &mut out).is_err());
    }
    assert!(p.along_into(&[0.], 0., &mut out).is_err());
    assert!(p.along_into(&[0.], 1., &mut out[..3]).is_err());
    assert_eq!(out, [7.; 8]);
    Ok(())
}

#[test]
fn packed_geometry_matches_each_vertex_and_exact_endpoints() -> Result<()> {
    use one_path::{Mode, sample_between};
    let circle = Path::circle([55., -21.], 45., 90.)?;
    let line = Path::line([-100., 0.], [100., 0.])?;
    let ink = Path::path(&[[0., 5.], [3., -4.], [2., 2.]], true)?;
    let compound = line.holes(std::slice::from_ref(&ink))?;
    let mut out = [0.; 16384];
    for a in [
        circle.clone(),
        circle.trim(0.12, 0.78)?,
        Path::point([0., 0.], 1.)?,
        Path::arc([-1., 1.], [20.; 2], 220., -420.)?,
        Path::arc([1., 2.], [20.; 2], 0., 0.00000001)?,
        Path::ellipse([-80., 0.], [1., 2.], 0.)?,
        ink.clone(),
        compound,
    ] {
        for b in [&line, &circle] {
            for t in [0., 1e-9, 0.25, 0.5, 0.999999, 1.] {
                for mode in [Mode::Straight, Mode::Bend] {
                    for zoom in [1., 1000.] {
                        let size = sample_between(&[(&a, b, t, mode)], zoom, &mut out)?;
                        let rows = a.between(b, t, mode)?.flatten(zoom)?;
                        assert_eq!(out[0], rows.len() as f64);
                        let mut k = 1;
                        for row in rows {
                            assert_eq!(out[k], row.len() as f64);
                            k += 1;
                            for (i, &p) in row.iter().enumerate() {
                                let actual = [out[k], out[k + 1]];
                                if i == 0 || i + 1 == row.len() {
                                    assert_eq!(p, actual)
                                }
                                for j in 0..2 {
                                    assert!((p[j] - actual[j]).abs() * zoom < 1e-7)
                                }
                                k += 2;
                            }
                        }
                        assert_eq!(k, size);
                    }
                }
            }
        }
    }
    Ok(())
}
#[test]
fn budgets_are_fallible() -> Result<()> {
    use one_path::{Mode, sample_between};
    let p = Path::line([1., 2.], [3., 4.])?;
    let mut out = [0.; 12];
    let pair = (&p, &p, 0.5, Mode::Bend);
    assert_eq!(sample_between(&[pair, pair], 1., &mut out)?, 12);
    assert!(sample_between(&[pair, pair], 1., &mut out[..11]).is_err());
    assert!(sample_between(&[pair], f64::NAN, &mut out).is_err());
    assert!(sample_between(&[(&p, &p, -0.5, Mode::Straight)], 1., &mut out).is_err());
    let many = p.holes(&std::array::from_fn::<_, 256, _>(|_| p.clone()))?;
    let mut buf = [5.; 16384];
    assert!(
        many.along_into(&[0.; 4096], 1., &mut buf)
            .unwrap_err()
            .contains("contourVisits")
    );
    assert_eq!(buf[0], 5.);
    Ok(())
}

#[test]
#[expect(
    clippy::disallowed_macros,
    reason = "One over-limit array per input keeps the rejection fixtures off the test thread's stack."
)]
fn native_request_caps_precede_output_access() -> Result<()> {
    use one_path::{Mode, sample_between};
    let p = Path::line([0., 0.], [1., 0.])?;
    let mut sentinel = [-1.; 6];
    let fractions = vec![0.; 65537];
    let pairs = vec![(&p, &p, 0.5, Mode::Bend); 65537];
    assert!(
        p.along_into(&fractions, 1., &mut sentinel)
            .unwrap_err()
            .contains("along.count")
    );
    assert!(
        sample_between(&pairs, 1., &mut sentinel)
            .unwrap_err()
            .contains("between.count")
    );
    assert_eq!(sentinel, [-1.; 6]);
    Ok(())
}
