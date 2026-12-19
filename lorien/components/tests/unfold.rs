//! The station knows which tasks it offers. Each task supplies its own parts.
use lorien::{
    Error, Point,
    Target::{At, Joined},
};
use lorien_components::Composition;

type Station = Composition<u8, 4, 1>;
const DOT: Point = Point::new(50., 50.);
const MAP: [lorien::Target; 4] = [At(DOT), at(20., 50.), at(80., 50.), Joined(0)];
const fn at(x: f64, y: f64) -> lorien::Target {
    At(Point::new(x, y))
}

fn station() -> Result<Station, Error> {
    let mut s = Station::new(DOT, [1, 2, 3, 4])?;
    s.plan([1, 2, 3, 4], &[MAP])?;
    Ok(s)
}

fn sound() -> Result<Composition<u8, 3, 1>, Error> {
    let mut task = Composition::new(Point::default(), [2, 21, 22])?;
    task.plan([2, 21, 22], &[[at(0., -10.), at(-8., 8.), at(8., 8.)]])?;
    Ok(task)
}

// A different local origin, number of parts and number of stops.
fn trace() -> Result<Composition<u8, 2, 2>, Error> {
    let mut task = Composition::new(Point::new(10., 10.), [3, 31])?;
    task.plan(
        [3, 31],
        &[[at(10., 10.), at(10., 25.)], [at(10., 5.), at(20., 25.)]],
    )?;
    Ok(task)
}

#[test]
fn choose_at_the_station_then_retrace_either_task_without_replanning() -> Result<(), Error> {
    let mut s = station()?;
    for id in [2, 3] {
        s.present(1., |_| Ok(()))?;
        assert_eq!(s.press(|i, _, _| i == id), Some(id));
        match s.release() {
            Some(2) => retrace(&mut s, sound()?, Point::new(12., 58.))?,
            Some(3) => retrace(&mut s, trace()?, Point::new(90., 65.))?,
            _ => panic!("lost the selected task"),
        }
    }
    Ok(())
}

fn retrace<const M: usize, const L: usize>(
    station: &mut Station,
    mut task: Composition<u8, M, L>,
    step: Point,
) -> Result<(), Error> {
    let mut draw = |t| {
        station.unfold(t, &mut task, |map, parts| {
            let (id, root) = parts[0];
            let anchor = map.iter().find(|p| p.0 == id).ok_or(Error::Unrelated)?.1;
            assert_eq!(root.ink(), anchor.ink());
            map[0].1.ink().require_same_origin(parts[1].1.ink())?;
            Ok((
                map.map(|(_, p)| (p.point(), p.separation())),
                parts.map(|(_, p)| (p.point(), p.separation())),
            ))
        })
    };
    let midway = draw(0.75)?;
    let map = draw(0.5)?;
    assert!(map.1[1..].iter().all(|p| *p == (map.1[0].0, 0.)));
    assert_eq!(draw(0.75)?, midway);
    assert_eq!(draw(1.)?.1[1], (step, 1.));
    assert_eq!(draw(0.75)?, midway);
    assert_eq!(draw(0.5)?, map);
    let quarter = draw(0.25)?;
    assert_eq!(quarter.1[0].1, 0.5);
    assert_eq!(draw(0.75)?, midway);
    assert_eq!(draw(0.25)?, quarter);
    let dot = draw(0.)?;
    assert_eq!(dot.0[0], (DOT, 1.));
    assert!(dot.0[1..].iter().chain(&dot.1).all(|p| *p == (DOT, 0.)));
    Ok(())
}

#[test]
fn arrival_moves_the_entrance_without_stealing_the_press() -> Result<(), Error> {
    let mut s = station()?;
    s.present(1., |_| Ok(()))?;
    let old = Point::new(20., 50.);
    s.press(|_, p, _| p == old);
    s.plan([1, 2, 3, 5], &[[At(DOT), at(20., 30.), MAP[2], At(old)]])?;
    s.present(1., |_| Ok(()))?;
    assert_eq!(s.release(), Some(2));
    let mut task = sound()?;
    s.unfold(0.75, &mut task, |_, parts| {
        assert_eq!(parts[1].1.point(), Point::new(16., 34.));
        Ok(())
    })?;
    assert_eq!(task.press(|_, p, _| p == Point::new(16., 34.)), Some(21));
    assert_eq!(task.release(), Some(21));
    s.unfold(0.5, &mut task, |_, _| Ok(()))?;
    assert_eq!(s.press(|_, p, _| p == old), Some(5));
    assert_eq!(s.release(), Some(5));
    // The live map is now a new starting place. Keep the arrival on reopening.
    s.plan([1, 2, 3, 5], &[[At(DOT), Joined(0), Joined(0), Joined(0)]])?;
    s.present(1., |map| {
        assert!(map.iter().all(|(_, part)| part.point() == DOT));
        Ok(())
    })?;
    s.present(0., |_| Ok(()))?;
    assert_eq!(s.press(|_, p, _| p == old), Some(5));
    Ok(())
}

#[test]
fn an_already_separated_start_cannot_replace_one_mark() -> Result<(), Error> {
    let mut s = station()?;
    let mut task = sound()?;
    task.present(0.5, |_| Ok(()))?;
    task.plan([2, 21, 22], &[[at(0., 0.), Joined(0), Joined(0)]])?;
    assert_eq!(
        s.unfold(0.5, &mut task, |_, _| Ok(())),
        Err(Error::Unrelated)
    );
    Ok(())
}

#[test]
fn a_skipped_fold_of_the_shared_mark_cancels_on_either_side() -> Result<(), Error> {
    let mut s = Composition::<_, 2, 3>::new(DOT, [1, 2])?;
    let open = [At(DOT), at(20., 50.)];
    s.plan([1, 2], &[open, [At(DOT), Joined(0)], open])?;
    let mut task = sound()?;
    s.unfold(0.5, &mut task, |_, _| Ok(()))?;
    assert_eq!(task.press(|id, _, _| id == 2), Some(2));
    s.unfold(1. / 6., &mut task, |_, _| Ok(()))?;
    assert_eq!(task.release(), None);
    let mut child = Composition::<_, 2, 3>::new(Point::default(), [2, 21])?;
    let apart = [at(0., 0.), at(0., 10.)];
    child.plan([2, 21], &[apart, [Joined(1), apart[1]], apart])?;
    s.unfold(0.5, &mut child, |_, _| Ok(()))?;
    assert_eq!(s.press(|id, _, _| id == 2), Some(2));
    s.unfold(1., &mut child, |_, _| Ok(()))?;
    assert_eq!(s.release(), None);
    Ok(())
}

#[test]
fn a_folded_passenger_stays_with_the_shared_mark() -> Result<(), Error> {
    let mut s = station()?;
    let mut map = MAP;
    map[3] = Joined(1);
    s.plan([1, 2, 3, 4], &[map])?;
    let mut task = sound()?;
    for t in [0., 0.25, 0.5, 0.75, 1., 0.25] {
        s.unfold(t, &mut task, |outer, inner| {
            assert_eq!(outer[3].1.point(), inner[0].1.point());
            Ok(())
        })?;
    }
    Ok(())
}

#[test]
fn invalid_entry_cannot_publish_or_consume_a_press() -> Result<(), Error> {
    let mut s = station()?;
    let mut task = sound()?;
    s.unfold(1., &mut task, |_, _| Ok(()))?;
    task.press(|id, _, _| id == 21);
    for t in [-0.01, 1.01, f64::NAN] {
        assert_eq!(s.unfold(t, &mut task, |_, _| Ok(())), Err(Error::Fraction));
    }
    for id in [4, 9] {
        let mut absent = Composition::<_, 1, 1>::new(DOT, [id])?;
        assert_eq!(
            s.unfold(1., &mut absent, |_, _| Ok(())),
            Err(Error::Unrelated)
        );
    }
    let mut remote = Composition::<_, 2, 1>::new(Point::default(), [2, 21])?;
    remote.plan([2, 21], &[[at(0., 0.), at(1e12, 0.)]])?;
    assert_eq!(
        s.unfold(1., &mut remote, |_, _| Ok(())),
        Err(Error::Coordinate)
    );
    assert_eq!(task.release(), Some(21));
    assert_eq!(s.press(|_, p, _| p == Point::new(20., 40.)), Some(2));
    Ok(())
}

#[test]
fn refusing_the_frame_after_both_parts_were_built_preserves_both_presses() -> Result<(), Error> {
    let mut s = station()?;
    let mut task = sound()?;
    s.unfold(1., &mut task, |_, _| Ok(()))?;
    assert_eq!(s.press(|id, _, _| id == 3), Some(3));
    assert_eq!(task.press(|id, _, _| id == 21), Some(21));
    let refused: Result<(), Error> = s.unfold(0., &mut task, |outer, inner| {
        assert_eq!(outer[2].1.point(), DOT);
        assert_eq!(inner[1].1.point(), DOT);
        Err(Error::Capacity)
    });
    assert_eq!(refused, Err(Error::Capacity));
    assert_eq!(s.release(), Some(3));
    assert_eq!(task.release(), Some(21));
    assert_eq!(task.press(|_, p, _| p == Point::new(12., 58.)), Some(21));
    s.unfold(0., &mut task, |_, _| Ok(()))?;
    assert_eq!(task.release(), None);
    assert_eq!(task.press(|_, _, _| true), None);
    Ok(())
}

#[test]
fn an_open_task_keeps_both_routes_until_the_map_returns() -> Result<(), Error> {
    let (mut s, mut a, mut b) = (station()?, sound()?, trace()?);
    s.unfold(0.75, &mut a, |_, _| Ok(()))?;
    assert_eq!(a.press(|id, _, _| id == 21), Some(21));
    let replace = [At(DOT), at(20., 30.), MAP[2], at(20., 50.)];
    assert_eq!(s.plan([1, 2, 3, 5], &[replace]), Err(Error::Unrelated));
    assert_eq!(
        a.plan([2, 21, 22], &[[At(DOT), Joined(0), Joined(0)]]),
        Err(Error::Unrelated)
    );
    assert_eq!(s.present(0., |_| Ok(())), Err(Error::Unrelated));
    assert_eq!(s.unfold(1., &mut b, |_, _| Ok(())), Err(Error::Unrelated));
    let mut copy = sound()?;
    assert_eq!(
        s.unfold(1., &mut copy, |_, _| Ok(())),
        Err(Error::Unrelated)
    );
    let mut another = station()?;
    another.unfold(0.75, &mut copy, |_, _| Ok(()))?;
    assert_eq!(
        s.unfold(0.5, &mut copy, |_, _| Ok(())),
        Err(Error::Unrelated)
    );
    assert_eq!(a.release(), Some(21));
    s.unfold(0.75, &mut a, |outer, _| {
        assert_eq!(outer[1].1.point(), Point::new(20., 45.));
        Ok(())
    })?;
    a.press(|id, _, _| id == 21);
    s.unfold(0.5, &mut a, |_, _| Ok(()))?;
    assert_eq!(a.release(), None);
    s.plan([1, 2, 3, 5], &[replace])?;
    s.unfold(1., &mut b, |_, _| Ok(()))?;
    Ok(())
}

#[test]
fn nested_folds_use_the_address_in_the_whole_journey() -> Result<(), Error> {
    let mut s = station()?;
    for count in 3..=16u8 {
        for i in 2..count {
            let mut a = Composition::<_, 2, 16>::new(Point::default(), [2, 21])?;
            let open = [at(0., 0.), at(100., 0.)];
            let mut plan = [open; 16];
            plan[usize::from(i - 1)][1] = Joined(0);
            a.plan([2, 21], &plan[..usize::from(count)])?;
            let joint = f64::from(count + i) / f64::from(2 * count);
            for near in [joint.next_down(), joint.next_up()] {
                s.unfold(near, &mut a, |_, _| Ok(()))?;
                assert_eq!(a.press(|id, _, _| id == 21), Some(21));
                s.unfold(joint, &mut a, |_, p| {
                    assert_eq!(p[1].1.separation(), 0., "{i}/{count}");
                    Ok(())
                })?;
                assert_eq!(a.release(), None);
                assert_eq!(a.press(|id, _, _| id == 21), None);
            }
            s.unfold(0.5, &mut a, |_, _| Ok(()))?;
        }
    }
    Ok(())
}
