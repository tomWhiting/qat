//! A bank knows identities and balances. Only the approached instrument
//! needs Duet's score, measured traces and reachable controls.
use lorien::{Area, Error, Point, Trace};
use lorien_components::{
    Detail::{Atom, Particle},
    detail,
    navigation::{
        Freedom::{Disabled, Free, Guided},
        Navigation,
    },
};
use lorien_web::{Pose, Score};

const FORMS: [(Point, &str); 2] = [
    (Point::new(320., 200.), "mix"),
    (Point::new(64., 64.), "ring"),
];

#[test]
fn one_live_duet_in_a_bank_of_five_hundred() -> Result<(), Error> {
    let bank = Navigation {
        across: Free,
        depth: Guided,
        time: Disabled,
    };
    let mut balances = [0.5; 500];
    let mut order = std::array::from_fn::<_, 500, _>(|i| i);
    let mut chosen = None;
    for index in 0_u16..500 {
        let origin = Point::new(40. * f64::from(index % 25), 32. * f64::from(index / 25));
        let cell = Area::rect(origin, 40., 32.)?;
        let Particle(dot) = detail(&cell, &FORMS)? else {
            panic!("built a mixer at a distance")
        };
        if dot == Point::new(100., 80.) {
            chosen = Some(order[usize::from(index)]);
        }
    }
    let id = chosen.ok_or(Error::Outside)?;
    assert_eq!(id, 52);
    assert!(bank.across.allows(false));
    assert!(!bank.depth.allows(false));
    let screen = Area::rect(Point::new(-250., 100.), 1600., 900.)?;
    let split = Trace::<2>::through(&[[0.5, 0.], [0.5, 1.]])?;
    let panes = screen.divide(split.line())?;
    let [work, other] = panes.parts();
    let neighbour = other.at(0.3, 0.7)?;
    let strip = Trace::<2>::through(&[[0., 0.125], [1., 0.125]])?;
    let small = work.divide(strip.line())?;
    assert_eq!(detail(&small.parts()[0], &FORMS)?, Atom("ring"));
    let cut = Trace::<2>::through(&[[0., 0.5], [1., 0.5]])?;
    let stack = work.divide(cut.line())?;
    let [dock, _] = stack.parts();
    assert_eq!(detail(&dock, &FORMS)?, Atom("mix"));
    bank.check_routes(0, id, &[0], &[Some(501), Some(502)])?;
    let size = dock.spans();
    let score = Score::new()?;
    let draw = |size: Point, middle, entry, detail, address| {
        score.draw(Pose {
            width: size.x,
            height: size.y,
            middle,
            ends: 0.5,
            entry,
            detail,
            address,
            stacked: false,
            opening: 1.,
            curls: [1.; 2],
        })
    };
    let before = draw(size, balances[id], 0., 0., 0.)?;
    let grab = before.traces[0].line().at(0.5)?.point;
    // The score uses dock pixels. Only the pointer travels in screen coordinates.
    let pointer = dock.at(grab.x / size.x, grab.y / size.y)?;
    balances[id] = dock.local(Point::new(pointer.x + 100., pointer.y))?.x;

    let edited = draw(size, balances[id], 0., 0., 0.)?;
    assert_ne!(edited.vertices, before.vertices);
    order.swap(52, 499);
    let slot = order
        .iter()
        .position(|&subject| subject == id)
        .ok_or(Error::Outside)?;
    for (height, expected) in [(0.125, "ring"), (0.5, "mix")] {
        let edge = Trace::<2>::through(&[[0., height], [1., height]])?;
        let moved = work.divide(edge.line())?;
        let [resized, _] = moved.parts();
        assert_eq!(detail(&resized, &FORMS)?, Atom(expected));
        let view = draw(resized.spans(), balances[order[slot]], 0., 0., 0.)?;
        if expected == "mix" {
            assert_eq!(view.vertices, edited.vertices);
        } else {
            assert!(view.traces[1].line().length() < edited.traces[1].line().length());
        }
        assert_eq!(other.at(0.3, 0.7)?, neighbour);
    }
    assert_eq!(slot, 499);
    assert_eq!(balances[order[52]], 0.5);
    // Follow the exact segment picked on the edited ring into its track.
    let ring = edited.traces[1].line();
    let picked = 0.375;
    let address = ring.nearest(ring.at(picked)?.point)?.fraction;
    assert!(bank.depth.allows(true));
    let balance = balances[order[slot]];
    assert!((balance - 0.625).abs() < 1e-12);
    let visit = |t: f64| draw(size, balance, -t.min(1.), (t - 1.).max(0.), address);
    let midpoint = visit(0.75)?;
    let track = visit(1.)?;
    let sample = visit(2.)?;
    // Follow the original pick independently of the address sent to the camera.
    let landed = sample.traces[1].line().at(picked)?.point;
    let onset = Point::new(0.32 * size.x, 0.5 * size.y);
    assert!(landed.distance(onset) < 1e-8, "{landed:?} missed {onset:?}");
    assert_ne!(sample.vertices, track.vertices);
    assert_eq!(visit(1.)?.vertices, track.vertices);
    assert_eq!(visit(0.75)?.vertices, midpoint.vertices);
    assert_eq!(visit(0.)?.vertices, edited.vertices);
    Ok(())
}
