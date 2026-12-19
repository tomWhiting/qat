use lorien::{Error, Point};
use lorien_components::Margin;

const fn begin(width: f64, height: f64) -> Margin {
    Margin {
        width,
        height,
        tools: 0.,
        note: 0.,
        full: 0.,
        push: 1.,
        tuck: 0.,
    }
}

#[test]
fn controls_share_a_point_then_a_line_then_a_side() -> Result<(), Error> {
    for (width, height) in [(1280., 760.), (390., 844.), (740., 360.), (320., 568.)] {
        let closed = begin(width, height);
        let origin = closed.layout()?;
        assert_eq!(origin.expand, origin.launcher);
        assert_eq!(origin.write, origin.launcher);
        assert_eq!(origin.mark, origin.launcher);
        let mut last = origin;
        for i in 0..=180 {
            let phase = f64::from(i) / 60.;
            let view = Margin {
                tools: phase.min(1.),
                note: (phase - 1.).clamp(0., 1.),
                full: (phase - 2.).clamp(0., 1.),
                ..closed
            }
            .layout()?;
            assert_eq!(view.launcher, origin.launcher);
            for (a, b) in [
                (last.expand, view.expand),
                (last.mark, view.mark),
                (last.write, view.write),
            ] {
                assert!(a.distance(b) < 3.);
                assert!(
                    (22.0..=width - 22.).contains(&b.x) && (22.0..=height - 22.).contains(&b.y)
                );
            }
            assert!((view.sheet[0] - last.sheet[0]).abs() < width / 20.);
            assert!((view.sheet[1] - last.sheet[1]).abs() < height / 20.);
            last = view;
        }
        assert!((last.launcher.distance(last.expand) - 44.).abs() < 1e-9);
        assert!((last.mark.distance(last.write) - 44.).abs() < 1e-9);
        assert_eq!(last.launcher.toward(last.write, 1. / 3.), last.expand);
        let [x, y, w, h] = last.sheet;
        assert!((x + w - width).abs() < 1e-9);
        assert!((y + h - height).abs() < 1e-9);
        if last.can_push {
            let index = usize::from(last.bottom);
            assert!((last.sheet[index] - last.work[2 + index]).abs() < 1e-9);
        } else {
            assert_eq!(last.work, origin.work);
        }
    }
    Ok(())
}

#[test]
fn no_view_changes_on_tuck_and_return() -> Result<(), Error> {
    for (width, height) in [(1560., 880.), (390., 844.)] {
        let setup = Margin {
            tools: 1.,
            note: 1.,
            full: 1.,
            ..begin(width, height)
        };
        let before = setup.layout()?;
        for i in 1..=50 {
            let pose = Margin {
                tuck: f64::from(i) / 50.,
                ..setup
            }
            .layout()?;
            let offset = Point::new(
                pose.sheet[0] - before.sheet[0],
                pose.sheet[1] - before.sheet[1],
            );
            let expected = Point::new(before.write.x + offset.x, before.write.y + offset.y);
            assert!(pose.write.distance(expected) < 1e-9);
            if i == 50 {
                assert!(pose.sheet[0] >= width || pose.sheet[1] >= height);
                assert_eq!(pose.work, begin(width, height).layout()?.work);
            }
        }
        assert_eq!(setup.layout()?, before);
    }
    Ok(())
}

#[test]
fn invalid_views_are_refused() {
    let regular = begin(1440., 880.);
    assert_eq!(
        Margin {
            full: f64::NAN,
            ..regular
        }
        .layout(),
        Err(Error::Fraction)
    );
    assert_eq!(
        Margin {
            height: 0.,
            ..regular
        }
        .layout(),
        Err(Error::Coordinate)
    );
}

#[test]
fn refusals_match_the_browser_boundary() {
    let valid = begin(740., 580.);
    for input in [
        Margin {
            width: 279.,
            ..valid
        },
        Margin {
            height: 16385.,
            ..valid
        },
    ] {
        assert_eq!(input.layout(), Err(Error::Coordinate));
    }
    for input in [
        Margin {
            tools: f64::NAN,
            ..valid
        },
        Margin { note: -1., ..valid },
        Margin {
            full: f64::INFINITY,
            ..valid
        },
        Margin {
            push: 1.01,
            ..valid
        },
        Margin {
            tuck: -0.01,
            ..valid
        },
    ] {
        assert_eq!(input.layout(), Err(Error::Fraction));
    }
}

#[test]
fn a_return_belongs_to_one_editor_and_can_land_only_once() {
    use lorien_components::margin::Tuck;
    let mut a = Tuck::new();
    let mut b = Tuck::new();
    a.park((9, 5));
    b.park((0, 0));
    assert_eq!(a.take_return(), None);
    assert!(a.reveal());
    assert!(!a.reveal());
    a.park((0, 0)); // Reverse before the original selection can be restored.
    assert!(a.reveal());
    assert_eq!(a.take_return(), Some((9, 5)));
    assert_eq!(a.take_return(), None);
    assert!(b.parked());
    assert!(b.reveal());
    assert_eq!(b.take_return(), Some((0, 0)));
    a.park((4, 6));
    assert!(a.reveal());
    assert_eq!(a.take_return(), Some((4, 6)));
}

#[test]
fn pushed_sheet_and_work_keep_one_boundary_until_the_last_frame() -> Result<(), Error> {
    for (width, height) in [
        (1920., 740.),
        (390., 844.),
        (16384., 16384.),
        (280., 16384.),
    ] {
        let setup = Margin {
            tools: 1.,
            note: 1.,
            full: 1.,
            ..begin(width, height)
        };
        let axis = usize::from(width < 740.);
        let edge = [width, height][axis];
        let extent = setup.layout()?.sheet[axis + 2];
        let mut last = 0.;
        for elapsed in [0., 205., 409.5, 409.97, 409.975, 409.98, 410.] {
            let t = elapsed / 410.;
            let tuck = t * t * 2.0_f64.mul_add(-t, 3.);
            let frame = Margin { tuck, ..setup }.layout()?;
            let expected = extent.mul_add(tuck - 1., edge);
            let boundary = frame.work[2 + axis];
            assert!(boundary >= last && boundary <= edge);
            assert!((boundary - expected).abs() < 1e-9);
            assert!(
                (frame.sheet[axis] - boundary).abs() < 1e-9,
                "{width}x{height} at {elapsed}: {} vs {boundary}",
                frame.sheet[axis]
            );
            last = boundary;
        }
    }
    Ok(())
}

#[test]
fn a_vanishing_reservation_does_not_require_a_new_coordinate_system() -> Result<(), Error> {
    let t = 409.975 / 410.;
    let tuck = t * t * 2.0_f64.mul_add(-t, 3.);
    let full = Margin {
        tools: 1.,
        note: 1.,
        full: 1.,
        ..begin(1920., 740.)
    };
    let near = Margin { tuck, ..full }.layout()?;
    assert!(near.work[2] < 1920.);
    let end = Margin { tuck: 1., ..full }.layout()?;
    assert_eq!(end.work[2].to_bits(), 1920.0_f64.to_bits());
    Ok(())
}
