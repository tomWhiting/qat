use super::*;

#[test]
fn only_complete_frames_are_published() -> Result<(), Error> {
    assert!(!bridge::ribbon_draw(500., 300., 0.).is_null());
    assert!(bridge::ribbon_count() > 0);
    for (w, v) in [(500., f64::NAN), (119., 0.), (500., 1.01)] {
        assert!(bridge::ribbon_draw(w, 300., v).is_null());
        assert_eq!(bridge::ribbon_count(), 0);
    }
    let mut few = [[0.; 8]; 12];
    let mut painter = Painter {
        view: View::new(400., 400.)?,
        out: &mut few,
        used: 0,
    };
    assert_eq!(painter.draw(0.), Err(Error::Capacity));
    Ok(())
}

#[test]
fn bounded_in_both_orientations_and_reversible() -> Result<(), Error> {
    #[expect(
        clippy::large_stack_arrays,
        reason = "One 80 KiB fixture on the native test thread. Hosts use the reusable thread-local buffer."
    )]
    let mut out = [[0.; 8]; BUDGET];
    for (w, h) in [
        (120., 120.),
        (320., 700.),
        (1090., 600.),
        (16384., 120.),
        (16384., 16384.),
    ] {
        let view = View::new(w, h)?;
        for i in -12..=12 {
            let bend = f64::from(i) / 12.;
            let mut painter = Painter {
                view,
                out: &mut out,
                used: 0,
            };
            painter.draw(bend)?;
            assert_eq!(painter.used, 2422);
            for row in &painter.out[..painter.used] {
                for pair in row[..4].as_chunks::<2>().0 {
                    assert!((0.0..=w).contains(&f64::from(pair[0])));
                    assert!((0.0..=h).contains(&f64::from(pair[1])));
                }
            }
            let p = view.screen(Point::new(
                view.along * 0.5,
                bend.mul_add(-view.rise(), view.across * 0.5),
            ));
            let grip = painter.out[painter.used - 1];
            assert!(p.distance(Point::new(grip[0].into(), grip[1].into())) < 0.001);
            assert!(
                (view.move_by(0., w.mul_add(-0.5, p.x), h.mul_add(-0.5, p.y))? - bend).abs()
                    < 1e-12
            );
        }
    }
    Ok(())
}

#[test]
fn independent_edits_survive_a_flatten_and_a_refusal() {
    use bend::{Action, Bend};
    let first = Bend::INITIAL.after(Action::Set(-0.314)).expect("first");
    let other = Bend::INITIAL.after(Action::FineIncrease).expect("second");
    let flat = first.after(Action::Straighten).expect("straighten");
    assert_eq!(flat.after(Action::Straighten), None);
    assert_eq!(other.after(Action::Restore), None);
    assert_eq!(flat.after(Action::Restore), Some(first));
    for invalid in [f64::NAN, f64::INFINITY, -1.001, 1.001] {
        assert_eq!(flat.after(Action::Set(invalid)), None);
    }
    assert!(bridge::ribbon_action(0., 0., 8, 0.).is_null());
    assert!(bridge::ribbon_action(0., 0.5, 255, 0.).is_null());
    assert!(bridge::ribbon_action(0.2, -0.3, 7, 0.).is_null());
    let mut next = flat.after(Action::Increase).expect("from zero");
    for _ in 0..5 {
        next = next.after(Action::FineDecrease).expect("toward zero");
    }
    assert_eq!(next.value.to_bits(), 0.0_f64.to_bits());
    assert!((next.after(Action::Restore).expect("recover").value - 0.01).abs() < 1e-12);
    assert_eq!(size_of::<Bend>(), 16);
}
