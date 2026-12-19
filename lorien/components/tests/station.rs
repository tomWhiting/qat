//! A station opens into tasks. Enter one task and its two steps separate.
//! The caller controls time. It never rebuilds history to change direction.
use lorien::{
    Error, Point,
    Target::{self, At, Joined},
};
use lorien_components::Composition;
type Station = Composition<u32, 5, 3>;
const IDS: [u32; 5] = [1, 2, 3, 4, 5];
const ROOT: Point = Point::new(50., 50.);
const fn at(x: f64, y: f64) -> Target {
    At(Point::new(x, y))
}
const OPEN: [[Target; 5]; 3] = [
    [At(ROOT), at(35., 50.), at(65., 50.), Joined(1), Joined(1)],
    [
        at(50., 95.),
        at(25., 25.),
        at(75., 25.),
        Joined(1),
        Joined(1),
    ],
    [
        at(50., 95.),
        at(50., 10.),
        at(90., 90.),
        at(20., 60.),
        at(80., 60.),
    ],
];
fn station() -> Result<Station, Error> {
    let mut s = Station::new(ROOT, IDS)?;
    s.plan(IDS, &OPEN)?;
    Ok(s)
}
type Picture = [(u32, Point, f64); 5];
fn draw(s: &mut Station, t: f64) -> Result<Picture, Error> {
    s.present(t, |parts| {
        Ok(parts.map(|(id, p)| (id, p.point(), p.separation())))
    })
}

#[test]
fn through_the_station_and_task_then_reverse_across_both_joins() -> Result<(), Error> {
    let mut s = station()?;
    let mut pictures = [[(0, ROOT, 0.); 5]; 97];
    for k in 0..=96u8 {
        let pose = draw(&mut s, f64::from(k) / 96.)?;
        if k <= 64 {
            assert_eq!(pose[3].1, pose[1].1);
            assert_eq!(pose[3].2, 0.);
        }
        if k == 32 {
            assert_eq!(pose[1].1, Point::new(35., 50.));
        }
        if k == 64 {
            assert_eq!(pose[1].1, Point::new(25., 25.));
        }
        if k == 80 {
            assert_eq!(pose[3], (4, Point::new(22.5, 42.5), 0.5));
        }
        pictures[usize::from(k)] = pose;
    }
    for k in (0..=96u8).rev() {
        assert_eq!(draw(&mut s, f64::from(k) / 96.)?, pictures[usize::from(k)]);
    }
    Ok(())
}

#[test]
fn enter_an_arriving_task_then_reverse_midway_back_to_the_dot() -> Result<(), Error> {
    let mut s = station()?;
    let map = draw(&mut s, 2. / 3.)?;
    let hit = |_: u32, p: Point, _: f64| p == map[1].1;
    assert_eq!(s.press(hit), Some(2));
    let ids = [1, 2, 3, 6, 7];
    let arrival = [
        At(map[0].1),
        at(50., 25.),
        At(map[2].1),
        At(map[1].1),
        Joined(3),
    ];
    let inside = [
        At(map[0].1),
        at(80., 80.),
        at(95., 80.),
        at(50., 10.),
        at(50., 60.),
    ];
    s.plan(ids, &[arrival, inside])?;
    let start = draw(&mut s, 0.)?;
    assert_eq!(start[..3], map[..3]);
    assert_eq!(start[3], (6, map[1].1, 0.));
    let during = draw(&mut s, 0.25)?;
    let arrived = draw(&mut s, 0.5)?;
    assert_eq!(s.release(), Some(2));
    assert_eq!(s.press(hit), Some(6));
    assert_eq!(s.release(), Some(6));
    let midway = draw(&mut s, 0.75)?;
    assert_eq!(midway[4], (7, Point::new(37.5, 42.5), 0.5));
    assert_eq!(draw(&mut s, 0.5)?, arrived);
    assert_eq!(draw(&mut s, 0.25)?, during);
    assert_eq!(draw(&mut s, 0.)?, start);
    s.plan(
        ids,
        &[
            OPEN[0],
            [At(ROOT), Joined(0), Joined(0), Joined(0), Joined(0)],
        ],
    )?;
    assert_eq!(draw(&mut s, 0.)?, start);
    let dot = draw(&mut s, 1.)?;
    assert_eq!(dot[0], (1, ROOT, 1.));
    assert!(
        dot[1..]
            .iter()
            .all(|&(_, p, extent)| p == ROOT && extent == 0.)
    );
    Ok(())
}

#[test]
fn arrival_moves_the_task_under_a_held_press() -> Result<(), Error> {
    let mut s = station()?;
    let shown = draw(&mut s, 2. / 3.)?;
    let pointer = shown[1].1;
    let hit = |_: u32, p: Point, _: f64| p.distance(pointer) < 1.;
    assert_eq!(s.press(hit), Some(2));
    // A new task takes the former position. Reuse only a folded slot.
    let ids = [1, 2, 3, 6, 5];
    s.plan(
        ids,
        &[[
            at(50., 95.),
            at(50., 25.),
            at(75., 25.),
            at(25., 25.),
            Joined(1),
        ]],
    )?;
    draw(&mut s, 1.)?;
    assert_eq!(s.release(), Some(2));
    assert_eq!(s.release(), None);
    assert_eq!(s.press(hit), Some(6));
    // Retire and replace. The new task must never inherit a pending gesture.
    let closed = [
        at(50., 95.),
        at(50., 25.),
        at(75., 25.),
        Joined(1),
        Joined(1),
    ];
    assert_eq!(s.plan(IDS, &[closed]), Err(Error::Unrelated));
    s.plan(ids, &[closed])?;
    draw(&mut s, 1.)?;
    s.plan(IDS, &OPEN[2..])?;
    draw(&mut s, 1.)?;
    assert_eq!(s.release(), None);
    Ok(())
}

#[test]
fn rejected_plans_and_drawings_keep_the_previous_journey_and_capture() -> Result<(), Error> {
    assert!(matches!(
        Station::new(ROOT, [1, 2, 1, 4, 5]),
        Err(Error::Unrelated)
    ));
    assert!(matches!(
        Composition::<u32, 1, 0>::new(ROOT, [1]),
        Err(Error::Capacity)
    ));
    assert!(matches!(
        Composition::<u32, 0, 1>::new(ROOT, []),
        Err(Error::Capacity)
    ));
    let mut s = station()?;
    assert_eq!(s.press(|_, _, _| true), None);
    let shown = draw(&mut s, 0.875)?;
    assert_eq!(s.press(|id, _, _| id == 4), Some(4));
    assert_eq!(s.plan(IDS, &[]), Err(Error::Capacity));
    assert_eq!(s.plan(IDS, &[OPEN[2]; 4]), Err(Error::Capacity));
    let mut invalid = [OPEN[2]; 3];
    invalid[2][1] = Joined(6);
    assert_eq!(s.plan(IDS, &invalid), Err(Error::Unrelated));
    invalid[2][1] = at(f64::NAN, 0.);
    assert_eq!(s.plan(IDS, &invalid), Err(Error::Coordinate));
    for bad in [f64::NAN, -0.01, 1.01, f64::INFINITY] {
        assert_eq!(
            s.present(bad, |_| -> Result<(), _> {
                panic!("invalid input reached drawing")
            }),
            Err(Error::Fraction)
        );
    }
    assert_eq!(
        s.present(0., |_| Err::<(), _>(Error::Capacity)),
        Err(Error::Capacity)
    );
    assert_eq!(s.release(), Some(4));
    assert_eq!(s.press(|_, p, _| p == shown[3].1), Some(4));
    s.cancel();
    assert_eq!(s.release(), None);
    assert_eq!(draw(&mut s, 0.875)?, shown);
    assert_eq!(draw(&mut s, 1. / 3.)?[1].1, Point::new(35., 50.));
    Ok(())
}

#[test]
fn successive_redirects_preserve_partial_extent_and_folded_passengers() -> Result<(), Error> {
    for f in [0., 0.125, 1. / 3., 0.5, 0.875, 1.] {
        let mut s = station()?;
        let before = draw(&mut s, f)?;
        // Two plans before the next paint, then an attempted draw of a
        // different leg that never reached the screen.
        s.plan(IDS, &OPEN[2..])?;
        s.plan(IDS, &[OPEN[2], OPEN[1]])?;
        assert_eq!(
            s.present(0.75, |_| Err::<(), _>(Error::Capacity)),
            Err(Error::Capacity)
        );
        s.plan(IDS, &[OPEN[2], OPEN[1]])?;
        assert_eq!(draw(&mut s, 0.)?, before);
        assert_eq!(draw(&mut s, 0.5)?[3].1, Point::new(20., 60.));
        assert_eq!(draw(&mut s, 1.)?[3].2, 0.);
        assert_eq!(draw(&mut s, 0.)?, before);
    }
    Ok(())
}

#[test]
fn skipping_the_fold_cancels_only_the_folded_press_in_either_direction() -> Result<(), Error> {
    let mut s = station()?;
    s.plan(IDS, &[OPEN[2], OPEN[1], OPEN[2]])?;
    for (start, end) in [(1. / 3., 1.), (1., 1. / 3.)] {
        draw(&mut s, start)?;
        assert_eq!(s.press(|id, _, _| id == 4), Some(4));
        assert_eq!(
            s.present(end, |_| Err::<(), _>(Error::Capacity)),
            Err(Error::Capacity)
        );
        assert_eq!(s.release(), Some(4));
        assert_eq!(s.press(|id, _, _| id == 4), Some(4));
        draw(&mut s, end)?;
        assert_eq!(s.release(), None);
        assert_eq!(s.press(|id, _, _| id == 2), Some(2));
        draw(&mut s, start)?;
        assert_eq!(s.release(), Some(2));
    }
    Ok(())
}

#[test]
fn a_press_does_not_survive_folding_even_if_the_subject_returns() -> Result<(), Error> {
    let mut s = station()?;
    draw(&mut s, 1.)?;
    assert_eq!(s.press(|id, _, _| id == 4), Some(4));
    draw(&mut s, 0.5)?;
    draw(&mut s, 1.)?;
    assert_eq!(s.release(), None);
    s.press(|_, _, _| true);
    assert_eq!(s.press(|_, _, _| false), None);
    assert_eq!(s.release(), None);
    Ok(())
}
