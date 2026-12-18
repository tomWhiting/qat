use lorien::{Error, Point};
use lorien_web::{Pose, Score};

const fn base() -> Pose {
    Pose {
        width: 1400.,
        height: 750.,
        middle: 0.54,
        stacked: false,
        ends: 0.385,
        opening: 1.,
        entry: 0.,
        detail: 0.,
        address: 0.,
        curls: [1., 0.56],
    }
}

#[test]
fn from_one_point_and_back_by_the_same_coordinates() -> Result<(), Error> {
    let score = Score::new()?;
    for (width, height) in [(1280., 650.), (390., 720.)] {
        let rest = Pose {
            width,
            height,
            stacked: width < height,
            opening: 0.,
            ..base()
        };
        let dot = score.draw(rest)?;
        for point in dot.vertices.iter().flatten() {
            assert_eq!(
                Point::new(point[0], point[1]),
                Point::new(width / 2., height / 2.)
            );
        }
        let mut previous = dot.vertices;
        for tick in 1..=96 {
            let t = f64::from(tick) / 96.;
            let picture = score.draw(Pose { opening: t, ..rest })?;
            for (new, old) in picture
                .vertices
                .iter()
                .flatten()
                .zip(previous.iter().flatten())
            {
                assert!(Point::new(new[0], new[1]).distance(Point::new(old[0], old[1])) < 25.);
            }
            previous = picture.vertices;
        }
        let restored = score.draw(rest)?;
        assert_eq!(restored.vertices, dot.vertices);
    }
    Ok(())
}

#[test]
fn both_cameras_keep_the_subject_and_move_the_other_side_beyond_the_edge() -> Result<(), Error> {
    let score = Score::new()?;
    for (width, height) in [(390., 720.), (1280., 640.)] {
        let rest = Pose {
            width,
            height,
            stacked: width < height,
            ..base()
        };
        let original = score.draw(rest)?;
        for side in [0, 1] {
            let mut previous = original.vertices;
            for tick in 1..=96 {
                let t = f64::from(tick) / 96.;
                let entry = if side == 0 { -t } else { t };
                let scene = score.draw(Pose { entry, ..rest })?;
                for (new, old) in scene
                    .vertices
                    .iter()
                    .flatten()
                    .zip(previous.iter().flatten())
                {
                    assert!(Point::new(new[0], new[1]).distance(Point::new(old[0], old[1])) < 20.);
                }
                for &[x, y] in &scene.vertices[side + 1] {
                    assert!((0.0..=width).contains(&x) && (0.0..=height).contains(&y));
                }
                if tick == 96 {
                    for &[x, y] in &scene.vertices[2 - side] {
                        assert!(x < 0. || y < 0. || x > width || y > height);
                    }
                    assert!(scene.traces[2 - side].line().length() > 10.);
                    let point = scene.centres[side];
                    assert!((point.x - width / 2.).abs() < 1e-8);
                }
                previous = scene.vertices;
            }
            assert_eq!(original.vertices, score.draw(rest)?.vertices);
        }
    }
    Ok(())
}

#[test]
fn the_line_that_takes_input_is_the_one_drawn() -> Result<(), Error> {
    let score = Score::new()?;
    for i in 0..=30 {
        let curl = f64::from(i) / 30.;
        let scene = score.draw(Pose {
            curls: [curl, 1. - curl],
            ..base()
        })?;
        for (trace, row) in scene.traces.iter().zip(&scene.vertices) {
            let line = trace.line();
            for point in row.iter().step_by(13) {
                let p = Point::new(point[0], point[1]);
                assert!(line.nearest(p)?.point.distance(p) < 1e-9);
            }
            for t in [0.2, 0.5, 0.8] {
                let anchor = line.at(t)?;
                assert!((line.nearest(anchor.point)?.fraction - t).abs() < 1e-10);
            }
        }
    }
    Ok(())
}

#[test]
fn reject_before_publishing_bad_geometry() -> Result<(), Error> {
    let score = Score::new()?;
    let good = score.draw(base())?;
    for bad in [
        Pose {
            opening: -1.,
            ..base()
        },
        Pose {
            entry: f64::NAN,
            ..base()
        },
        Pose {
            height: 0.,
            ..base()
        },
        Pose {
            width: 16385.,
            ..base()
        },
        Pose {
            middle: 1.,
            ..base()
        },
        Pose {
            curls: [-0.01, 1.],
            ..base()
        },
    ] {
        assert!(score.draw(bad).is_err());
    }
    assert_eq!(good.vertices, score.draw(base())?.vertices);
    Ok(())
}

#[test]
fn into_a_note_the_address_stays_in_view() -> Result<(), Error> {
    let score = Score::new()?;
    for (width, height) in [(320., 470.), (390., 710.), (1440., 720.)] {
        for (entry, index) in [(-1., 1), (1., 2)] {
            for address in [0.035, 0.2, 0.5, 0.8, 0.965] {
                let pose = Pose {
                    width,
                    height,
                    entry,
                    address,
                    stacked: width < height,
                    ..base()
                };
                let start = score.draw(pose)?;
                let mut last = start.traces[index].line().at(address)?.point;
                for j in 1..=96 {
                    let now = score.draw(Pose {
                        detail: f64::from(j) / 96.,
                        ..pose
                    })?;
                    let line = now.traces[index].line();
                    let anchor = line.at(address)?.point;
                    assert!(
                        anchor.x >= 0. && anchor.x <= width && anchor.y >= 0. && anchor.y <= height
                    );
                    assert!(anchor.distance(last) < width.max(height) * 0.08);
                    assert!(line.length() > 0.);
                    if j == 96 {
                        assert!((0.32_f64.mul_add(-width, anchor.x)).abs() < 1e-8);
                        let after = line.at(address + 1. / 4000.)?.point;
                        assert!((after.x - anchor.x - width / 160.).abs() < 1e-8);
                        assert!(
                            (line.nearest(after)?.fraction - address - 1. / 4000.).abs() < 1e-11
                        );
                    }
                    last = anchor;
                }
                assert_eq!(start.vertices, score.draw(pose)?.vertices);
            }
        }
    }
    Ok(())
}

#[test]
fn the_two_parts_are_small_round_neighbours_before_the_divider_opens() -> Result<(), Error> {
    let score = Score::new()?;
    for (width, height) in [(1140., 615.), (390., 710.)] {
        let stacked = width < height;
        for curls in [[0., 0.], [1., 0.56]] {
            let frame = score.draw(Pose {
                width,
                height,
                stacked,
                opening: 0.25,
                curls,
                ..base()
            })?;
            let middle = Point::new(width / 2., height / 2.);
            let [left, right] = frame.centres;
            assert!(left.distance(middle) > 10. && left.distance(middle) < 36.);
            assert!(right.distance(middle) > 10. && right.distance(middle) < 36.);
            assert!(if stacked {
                left.y < middle.y && right.y > middle.y
            } else {
                left.x < middle.x && right.x > middle.x
            });
            assert!(frame.traces[0].line().length() < 1.);
            for (i, centre) in frame.centres.into_iter().enumerate() {
                for [x, y] in frame.vertices[i + 1] {
                    assert!((3.0..12.0).contains(&Point::new(x, y).distance(centre)));
                }
            }
        }
    }
    Ok(())
}
