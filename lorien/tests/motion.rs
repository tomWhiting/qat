use lorien::{
    Area, Error, Motion, Point,
    Target::{At, Joined},
    Trace,
};

#[test]
fn a_fresh_plan_cannot_replace_a_displayed_child() -> Result<(), Error> {
    let root = Point::default();
    let pair = |x| [At(root), At(Point::new(x, 0.))];
    let plan = |a, b| Motion::from_point(root)?.to(pair(a))?.to(pair(b));
    let mut last = None;
    let draw = |x: [lorien::Slot<'_>; 2]| Ok(x[1].point().x);
    assert_eq!(plan(30., 30.)?.present_after(&mut last, 1., draw)?, 30.);
    assert_eq!(
        plan(290., 290.)?.present_after(&mut last, 0.01, draw),
        Err(Error::Unrelated)
    );
    assert_eq!(plan(30., 290.)?.present_after(&mut last, 0.01, draw)?, 32.6);
    assert_eq!(plan(30., 290.)?.present_after(&mut last, 0.5, draw)?, 160.);
    assert_eq!(
        plan(30., 90.)?.present_after(&mut last, 0.5, draw),
        Err(Error::Unrelated)
    );
    assert_eq!(
        plan(160., 290.)?.present_after(&mut last, 0.75, |_| Err::<(), _>(Error::Capacity)),
        Err(Error::Capacity)
    );
    assert_eq!(plan(160., 30.)?.present_after(&mut last, 0.5, draw)?, 95.);
    Ok(())
}

#[test]
fn rebuilt_slots_keep_their_parent_and_extent_even_at_identical_positions() -> Result<(), Error> {
    let p = Point::default();
    let seed = Motion::from_point(p)?;
    let start = [At(p), At(p), Joined(0)];
    let end = [At(p), At(p), At(p)];
    let mut last = None;
    let refuse = |_: [lorien::Slot<'_>; 3]| -> Result<(), Error> {
        panic!("disconnected drawing reached the caller")
    };
    seed.to(start)?
        .to(end)?
        .present_after(&mut last, 0., |_| Ok(()))?;
    let swapped = seed.to([At(p), At(p), Joined(1)])?.to(end)?;
    assert_eq!(
        swapped.present_after(&mut last, 0.5, refuse),
        Err(Error::Unrelated)
    );
    seed.to(start)?
        .to(end)?
        .present_after(&mut last, 0.5, |_| Ok(()))?;
    assert_eq!(
        seed.to(end)?
            .to(start)?
            .present_after(&mut last, 0., refuse),
        Err(Error::Unrelated)
    );
    let reverse = last.as_ref().expect("displayed").to(start)?;
    reverse.present_after(&mut last, 0., |[_, _, child]| {
        assert_eq!(child.separation(), 0.5);
        Ok(())
    })
}

#[test]
fn only_a_surviving_anchor_can_give_or_take_a_part() -> Result<(), Error> {
    let p = Point::new(4., 7.);
    let q = Point::new(9., 3.);
    let seed = Motion::<3>::from_point(p)?;
    let open = seed.to([At(p), At(q), Joined(0)])?;
    for invalid in [
        [At(p), Joined(3), At(q)],     // missing
        [At(p), Joined(1), At(q)],     // self
        [Joined(1), Joined(0), At(q)], // cycle
        [Joined(2), At(q), At(p)],     // exchange a source for its child
        [At(p), At(q), Joined(1)],     // relocate a hidden part
    ] {
        assert_eq!(open.to(invalid).err(), Some(Error::Unrelated));
    }
    assert_eq!(Motion::<0>::from_point(p).err(), Some(Error::Capacity));
    assert_eq!(
        open.to([At(p), At(Point::new(f64::NAN, 0.)), At(q)]).err(),
        Some(Error::Coordinate)
    );
    assert_eq!(open.at(f64::INFINITY).err(), Some(Error::Fraction));
    assert_eq!(open.at(1.)?[1].point(), q);
    Ok(())
}

#[test]
fn point_line_region_and_return_share_the_same_addresses() -> Result<(), Error> {
    let centre = Point::new(10., 10.);
    let area = Area::rect(Point::default(), 20., 20.)?;
    let corners = [
        At(area.at(0., 0.)?),
        At(area.at(1., 0.)?),
        At(area.at(1., 1.)?),
        At(area.at(0., 1.)?),
    ];
    let line = Trace::<2>::through(&[area.at(0., 0.5)?, area.at(1., 0.5)?])?;
    let ends = [
        At(line.line().at(0.)?.point),
        At(line.line().at(1.)?.point),
        Joined(1),
        Joined(0),
    ];
    let segment = Motion::from_point(centre)?.to(ends)?;
    let opening = segment.to(corners)?;
    let returning = opening.to(ends)?;
    assert_eq!(segment.at(1.)?, opening.at(0.)?);
    for k in 0..=64 {
        let t = f64::from(k) / 64.;
        let frame = opening.at(t)?;
        assert_eq!(frame, returning.at(1. - t)?);
        assert_eq!(frame[2].separation().to_bits(), t.to_bits());
        assert_eq!(frame[0].separation().to_bits(), 1f64.to_bits());
    }
    Ok(())
}

#[test]
fn moving_parent_and_nested_split_stay_reversible() -> Result<(), Error> {
    let a = Point::new(0., 0.);
    let b = Point::new(16., 8.);
    let c = Point::new(0., 16.);
    let seed = Motion::<3>::from_point(a)?;
    let first = seed.to([At(b), At(c), Joined(1)])?;
    let [parent, child, folded] = first.at(0.25)?;
    assert_eq!(parent.point(), Point::new(4., 2.));
    assert_eq!(child.point(), Point::new(0., 4.));
    assert_eq!(folded.point(), child.point());
    assert_eq!(folded.separation().to_bits(), 0f64.to_bits());
    let next = first.to([Joined(1), At(c), At(b)])?;
    let [departing, kept, arriving] = next.at(0.5)?;
    assert_eq!(kept.point(), c);
    assert_eq!(departing.point(), arriving.point());
    assert_eq!(next.at(1.)?[0].point(), c);
    assert_eq!(next.at(0.)?, first.at(1.)?);
    Ok(())
}

#[test]
fn follow_a_fork_without_shortcuts_or_stray_ink() -> Result<(), Error> {
    let a = Point::new(0., 0.);
    let turn = Point::new(4., 0.);
    let b = Point::new(4., 4.);
    let route = Trace::<3>::through(&[a, turn, b])?;
    let [origin] = Motion::from_point(a)?.at(0.)?;
    let mut seen = [a; 3];
    let mut slots = seen.iter_mut();
    let tip = origin.follow(route.line(), 0.75, |q| {
        *slots.next().expect("three samples") = q.point();
    })?;
    assert_eq!(seen, [a, turn, Point::new(4., 2.)]);
    assert_eq!(tip.point(), seen[2]);
    let [first, rest] = route.line().split(0.75)?;
    let mut stray = false;
    assert_eq!(
        origin.follow(rest, 1., |_| stray = true),
        Err(Error::Unrelated)
    );
    assert_eq!(
        origin.follow(first, f64::NAN, |_| stray = true),
        Err(Error::Fraction)
    );
    assert!(!stray);
    assert_eq!(tip.follow(rest, 1., |_| {})?.point(), b);
    assert_eq!(tip.follow(first.reverse(), 1., |_| {})?, origin);
    Ok(())
}

#[test]
fn descendants_cannot_escape_a_folded_parent() -> Result<(), Error> {
    let a = Point::new(5., 2.);
    let b = Point::new(15., 2.);
    let [parent, child] = Motion::from_point(a)?.at(1.)?;
    let line = Trace::<2>::through(&[a, b])?;
    assert_eq!(
        child.follow(line.line(), 1., |_| panic!("stray")),
        Err(Error::Unrelated)
    );
    assert_eq!(child.branch(b, 1.)?, child);
    assert_eq!(parent.branch(b, 0.)?, child);
    assert_eq!(
        parent.branch(b, 0.5)?.branch(b, 0.5)?.point(),
        Point::new(11.25, 2.)
    );
    assert_eq!(child.branch(b, -1.), Err(Error::Fraction));
    assert_eq!(
        child.branch(Point::new(f64::NAN, 0.), 0.),
        Err(Error::Coordinate)
    );
    Ok(())
}

#[test]
fn common_origin_survives_all_legs_and_both_sides_of_a_fork() -> Result<(), Error> {
    let a = Point::new(1., 1.);
    let b = Point::new(1., 11.);
    let c = Point::new(6., 11.);
    let seed = Motion::from_point(a)?;
    let [root, _] = seed.at(0.)?;
    let leg = seed.to([At(b), At(c)])?.to([At(c), Joined(0)])?;
    let [parent, child] = leg.at(0.75)?;
    root.require_same_origin(parent)?;
    let line = Trace::<2>::through(&[child.point(), b])?;
    let tip = child.follow(line.line(), 1., |_| {})?.branch(c, 0.5)?;
    assert_eq!(parent.require_same_origin(tip)?, tip);
    let [other] = Motion::from_point(tip.point())?.at(1.)?;
    assert_eq!(root.require_same_origin(other), Err(Error::Unrelated));
    Ok(())
}

#[test]
fn redirect_begins_with_the_last_accepted_pose() -> Result<(), Error> {
    let a = Point::default();
    let b = Point::new(8., 8.);
    let c = Point::new(4., 16.);
    let mut split = Motion::from_point(a)?.to([At(b), At(c)])?;
    let shown = split.at(0.25)?;
    split.present(0.25, |[root, child]| {
        root.ink().require_same_origin(child.ink())?;
        Ok(())
    })?;
    assert_eq!(
        split.present(0.875, |_| Err::<(), _>(Error::Capacity)),
        Err(Error::Capacity)
    );
    assert_eq!(
        split.present(f64::NAN, |_| -> Result<(), _> {
            panic!("invalid pose reached builder")
        }),
        Err(Error::Fraction)
    );
    let _preview = split.at(1.)?;
    let next = [At(a), Joined(0)];
    let mut closing = split.to(next)?;
    assert_eq!(closing.at(0.)?, shown);
    assert_eq!(
        closing.present(1., |_| Err::<(), _>(Error::Capacity)),
        Err(Error::Capacity)
    );
    assert_eq!(closing.to([At(b), At(c)])?.at(0.)?, shown);
    closing.present(0.5, |_| Ok(()))?;
    let again = closing.to([At(b), At(c)])?;
    assert_eq!(again.at(0.)?, closing.at(0.5)?);
    assert_eq!(again.at(1.)?, split.at(1.)?);
    Ok(())
}

#[test]
fn folded_descendant_keeps_its_parent_on_interruption() -> Result<(), Error> {
    let a = Point::default();
    let b = Point::new(2., 3.);
    let c = Point::new(4., 6.);
    let open = [At(b), At(c), Joined(1)];
    let mut split = Motion::from_point(a)?.to(open)?;
    split.present(0.5, |_| Ok(()))?;
    assert_eq!(
        split.to([At(b), At(c), Joined(0)]).err(),
        Some(Error::Unrelated)
    );
    let mut closing = split.to([At(a), Joined(0), Joined(0)])?;
    assert_eq!(closing.at(0.)?, split.at(0.5)?);
    closing.present(0.5, |_| Ok(()))?;
    assert_eq!(closing.to(open)?.at(0.)?, closing.at(0.5)?);
    closing.present(1., |_| Ok(()))?;
    assert_eq!(closing.to(open)?.at(0.)?, split.at(0.)?);
    Ok(())
}

#[test]
fn first_refusal_cannot_promote_an_unseen_destination() -> Result<(), Error> {
    let mut opening = Motion::from_point(Point::default())?
        .to([At(Point::new(8., 4.)), At(Point::new(10., 3.))])?;
    assert_eq!(
        opening.present(0.8, |_| Err::<(), _>(Error::Capacity)),
        Err(Error::Capacity)
    );
    let retry = opening.to([At(Point::new(6., 3.)), At(Point::new(5., 1.))])?;
    assert_eq!(retry.at(0.)?, opening.at(0.)?);
    Ok(())
}

#[test]
fn unrepresentable_extent_cannot_be_published_as_folded() -> Result<(), Error> {
    let a = Point::default();
    let tiny = f64::from_bits(1);
    let mut opening = Motion::from_point(a)?.to([At(a), At(Point::new(4., 3.))])?;
    opening.present(tiny, |[_, part]| {
        assert_eq!(part.ink().branch(a, 0.25), Err(Error::Precision));
        Ok(())
    })?;
    let mut gathering = opening.to([At(a), Joined(0)])?;
    assert_eq!(gathering.present(0.75, |_| Ok(())), Err(Error::Precision));
    assert_eq!(gathering.to([At(a), At(a)])?.at(0.)?, opening.at(tiny)?);
    Ok(())
}

#[test]
fn every_three_slot_leg_can_turn_back_or_continue_at_the_shown_pose() -> Result<(), Error> {
    // Reach every direct arrangement from three live slots, including
    // coincident siblings. Only test legs admitted by the public planner.
    let a = Point::default();
    let b = Point::new(8., 16.);
    let options = [At(a), At(b), Joined(0), Joined(1), Joined(2)];
    let arrangements = || (0..125).map(|n| [options[n % 5], options[n / 5 % 5], options[n / 25]]);
    let all = Motion::from_point(a)?.to([At(a), At(b), At(b)])?;
    let mut admitted = 0;
    for from in arrangements() {
        let Ok(source) = all.to(from) else { continue };
        for to in arrangements() {
            let Ok(mut leg) = source.to(to) else { continue };
            admitted += 1;
            for t in [0., 0.25, 0.5, 0.875, 1.] {
                leg.present(t, |_| Ok(()))?;
                for (target, end) in [(from, 0.), (to, 1.)] {
                    let redirected = leg.to(target)?;
                    assert_eq!(redirected.at(0.)?, leg.at(t)?);
                    assert_eq!(redirected.at(1.)?, leg.at(end)?);
                    assert_eq!(redirected.at(0.5)?, leg.at(f64::midpoint(t, end))?);
                }
            }
        }
    }
    // 38 direct arrangements, 940 legal ordered pairs including rest.
    assert_eq!(admitted, 940);
    Ok(())
}

#[test]
fn a_join_is_exact_without_snapping_its_neighbours() -> Result<(), Error> {
    let here = Point::default();
    let open = [At(here), At(Point::new(1., 0.))];
    let mut stops = [open; 22];
    let mut journey = lorien::Journey::<2, 22>::new(here)?;
    for index in 1..22u8 {
        let slot = usize::from(index) - 1;
        stops[slot] = [At(here), Joined(0)];
        journey.plan(&stops)?;
        let joint = f64::from(index) / 22.;
        let mut size = |t| journey.present(t, |[_, item]| Ok(item.separation()));
        if index > 1 {
            assert!(size(joint.next_down())? > 0.);
        }
        assert_eq!(size(joint)?, 0., "join {index}");
        assert!(size(joint.next_up())? > 0.);
        assert_eq!(
            journey.present_tracking(0., Some(2), |_| -> Result<(), Error> {
                panic!("invalid tracking slot reached drawing")
            }),
            Err(Error::Capacity)
        );
        if index > 1 {
            let ((), folded) = journey.present_tracking(joint.next_down(), Some(1), |_| Ok(()))?;
            assert!(folded, "missed join {index} between adjacent samples");
        }
        journey.present(0., |_| Ok(()))?;
        stops[slot] = open;
    }
    Ok(())
}
