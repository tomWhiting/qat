//! One local composition, two callers. Run with
//! `cargo test --locked --offline -p lorien-components --test composition_trial`
//! No scene tree. Each open split borrows its parent and seam and stores
//! two offers. The fixtures use at most three knots per trace.
#![forbid(unsafe_code)]

#[path = "composition_trial/model.rs"]
mod model;

use lorien::{Area, Error, MAX_DEPTH, Point, Trace};
use model::{Offer, Place};

mod recording {
    use super::{Area, Error, Offer, Place, Point, Trace};
    use crate::model::Mark;

    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    enum Subject {
        Take,
        Lead,
        Harmony,
        Timing,
        Pitch,
    }

    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    enum Action {
        Unfold,
        SetLevel,
        Edit,
    }

    type Work<'a> = Place<'a, Subject, Action>;

    const fn open(subject: Subject, effect: &'static str) -> Offer<Subject, Action> {
        Offer {
            subject,
            action: Action::Unfold,
            effect,
            help: "Return to the mix to hear both voices.",
        }
    }

    const VOICES: [Offer<Subject, Action>; 2] = [
        open(Subject::Lead, "Show the lead's timing and pitch."),
        open(Subject::Harmony, "Show the harmony's timing and pitch."),
    ];

    const EDITORS: [Offer<Subject, Action>; 2] = [
        Offer {
            subject: Subject::Timing,
            action: Action::Edit,
            effect: "Move the onset.",
            help: "Pitch stays fixed.",
        },
        Offer {
            subject: Subject::Pitch,
            action: Action::Edit,
            effect: "Change the note.",
            help: "Onset stays fixed.",
        },
    ];

    // The guide is a location only. The waveform and its handle share a vertex.
    fn wave(area: &Area<'_>, handle: &Mark<'_, Subject, Action>) -> Result<Trace<3>, Error> {
        Trace::through(&[area.at(0., 1.)?, handle.centre(), area.at(1., 1.)?])
    }

    #[test]
    fn inspect_edit_unfold_and_return_in_one_frame() -> Result<(), Error> {
        let take = Work {
            area: Area::rect(Point::new(10., 20.), 400., 200.)?,
            offer: open(Subject::Take, "Work with the two voices separately."),
        };
        // A single local seam locates the level guide now and divides voices later.
        let seam = Trace::<2>::through(&[[0.5, 1.], [0.5, 0.]])?;
        let project = |t| {
            let p = seam.line().at(t)?.point;
            take.area.at(p.x, p.y)
        };
        let guide = Trace::<2>::through(&[project(0.)?, project(1.)?])?;
        let adjust = Offer {
            subject: take.offer.subject,
            action: Action::SetLevel,
            effect: "Set the peak for this recording.",
            help: "Move up to raise the level. The voices keep their relative levels.",
        };
        let mut level = 0.25;
        let peak = adjust.on(guide.line(), level)?;
        // A nonvisual caller can inspect both choices before committing either.
        assert_eq!(peak.offer.subject, take.offer.subject);
        assert_eq!(peak.offer.action, Action::SetLevel);
        assert_eq!(take.offer.action, Action::Unfold);
        assert_eq!(peak.offer.effect, "Set the peak for this recording.");
        assert!(peak.offer.help.contains("Move up"));
        let drawn = wave(&take.area, &peak)?.line().at(0.5)?.point;
        assert_eq!(drawn, Point::new(210., 170.));
        assert_eq!(peak.pick(drawn, 4.), Some(&adjust));
        let moved = Point::new(210., 70.);
        assert_eq!(peak.pick(moved, 4.), None);
        level = peak.address(moved)?;
        let edited = adjust.on(guide.line(), level)?;
        assert_eq!(edited.pick(drawn, 4.), None);
        assert_eq!(edited.pick(moved, 4.), Some(&adjust));
        assert_eq!(
            edited.address(Point::new(f64::NAN, 70.)),
            Err(Error::Coordinate)
        );
        assert_eq!(adjust.on(guide.line(), 1.1).err(), Some(Error::Fraction));
        assert_eq!(edited.pick(moved, f64::INFINITY), None);
        assert_eq!(take.area.depth(), 0);

        let mix = take.unfold(seam.line(), VOICES)?;
        let [lead, harmony] = mix.children();
        for voice in [&lead, &harmony] {
            assert_eq!(mix.pick(voice.area.at(0.5, 0.5)?)?, voice.offer);
        }
        assert_eq!(lead.area.at(0., 0.)?, take.area.at(0., 0.)?);
        assert_eq!(harmony.area.at(1., 1.)?, take.area.at(1., 1.)?);
        assert_eq!(lead.area.at(1., 1. - level)?, edited.centre());
        assert_eq!(harmony.area.at(0., 1. - level)?, edited.centre());
        assert_eq!(mix.pick(moved)?, lead.offer);
        let split = Trace::<2>::through(&[[0., 0.5], [1., 0.5]])?;
        let work = lead.unfold(split.line(), EDITORS)?;
        let [timing, pitch] = work.children();
        assert_eq!(work.pick(timing.area.at(0.5, 0.5)?)?, EDITORS[0]);
        assert_eq!(work.pick(pitch.area.at(0.5, 0.5)?)?, EDITORS[1]);

        assert_eq!(work.origin.offer, lead.offer);
        let returned = adjust.on(guide.line(), level)?;
        assert_eq!(returned.offer.subject, mix.origin.offer.subject);
        assert_eq!(
            wave(&mix.origin.area, &returned)?.line().at(0.5)?.point,
            moved
        );
        Ok(())
    }

    #[test]
    fn moving_a_boundary_cannot_redirect_an_edit_to_the_new_occupant() -> Result<(), Error> {
        let take = Work {
            area: Area::rect(Point::default(), 400., 200.)?,
            offer: open(Subject::Take, "Open voices."),
        };
        let seam = Trace::<3>::through(&[[0.5, 0.], [0.6, 0.5], [0.5, 1.]])?;
        let mix = take.unfold(seam.line(), VOICES)?;
        let [lead, harmony] = mix.children();
        let neighbour = harmony.area.at(0.5, 0.5)?;
        let initial = Trace::<2>::through(&[[0., 0.5], [1., 0.5]])?;
        let work = lead.unfold(initial.line(), EDITORS)?;
        let pointer = lead.area.at(0.25, 0.6)?;
        let active = work.pick(pointer)?;
        assert_eq!(active.subject, Subject::Pitch);
        // Draft and local caret stay with each editor, even when inactive.
        let mut drafts = [
            (Subject::Timing, "12", 1),
            (Subject::Pitch, "C", 0),
            (Subject::Harmony, "hold", 2),
        ];
        // Move partway and reverse without changing the active editor.
        for y in [0.5, 0.575, 0.65, 0.575, 0.5] {
            let line = Trace::<2>::through(&[[0., y], [1., y]])?;
            let step = lead.unfold(line.line(), EDITORS)?;
            let editor = step.resolve(active.subject).expect("retained pitch");
            let middle = editor.area.at(0.5, 0.5)?;
            assert!(middle.distance(lead.area.at(0.5, f64::midpoint(1., y))?) < 1e-9);
            assert_eq!(step.pick(middle)?, active);
            assert_eq!(mix.pick(neighbour)?, harmony.offer);
        }
        let next = Trace::<2>::through(&[[0., 0.8], [1., 0.8]])?;
        let moved = lead.unfold(next.line(), EDITORS)?;
        assert_eq!(moved.pick(pointer)?.subject, Subject::Timing);

        // Restore by subject. Replaying the same point would edit Timing.
        let restored = moved.resolve(active.subject).expect("one pitch editor");
        let destination = restored.area.at(0.5, 0.5)?;
        assert_eq!(moved.pick(destination)?, active);
        assert!(moved.resolve(Subject::Harmony).is_none());
        let twice = lead.unfold(next.line(), [active; 2])?;
        assert!(twice.resolve(active.subject).is_none());

        let focus = restored.offer.subject;
        let editor = drafts
            .iter_mut()
            .find(|(id, ..)| *id == focus)
            .expect("active draft");
        (editor.1, editor.2) = ("D", 1);
        assert_eq!(
            drafts,
            [
                (Subject::Timing, "12", 1),
                (Subject::Pitch, "D", 1),
                (Subject::Harmony, "hold", 2)
            ]
        );
        assert_eq!(harmony.area.at(0.5, 0.5)?, neighbour);
        assert_eq!(mix.pick(neighbour)?, harmony.offer);
        assert_eq!(moved.pick(neighbour), Err(Error::Outside));

        let folded = Trace::<3>::through(&[[0., 0.5], [0.8, 0.], [1., 0.5]])?;
        assert_eq!(
            lead.unfold(folded.line(), EDITORS).err(),
            Some(Error::Crossing)
        );
        assert_eq!(moved.pick(pointer)?.subject, Subject::Timing);
        assert_eq!(moved.pick(destination)?, active);
        Ok(())
    }
}

mod station {
    use super::{Area, Error, Offer, Place, Point, Trace};
    use lorien_components::Rows;

    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    enum Operation {
        Open,
        Focus,
        Read(u16),
    }

    #[test]
    fn terminal_and_readings_keep_their_addresses_when_rearranged() -> Result<(), Error> {
        let terminal = Offer {
            subject: 47,
            action: Operation::Focus,
            effect: "Direct typing to session 47.",
            help: "Return to the readings without closing the session.",
        };
        let readings = Offer {
            subject: 29,
            action: Operation::Open,
            effect: "Inspect packet times.",
            help: "Read a sample to hear its duration.",
        };
        let station = Place {
            area: Area::rect(Point::default(), 600., 300.)?,
            offer: Offer {
                subject: 13,
                action: Operation::Open,
                effect: "Open this station.",
                help: "Choose the terminal or packet times.",
            },
        };
        let seam = Trace::<2>::through(&[[0.6, 0.], [0.6, 1.]])?;
        let side_by_side = station.unfold(seam.line(), [terminal, readings])?;
        let [console, graph] = side_by_side.children();
        let caret = Rows::new(&console.area, 3)?.at(1, 0.8)?;
        assert_eq!(side_by_side.pick(caret)?, terminal);
        let samples = [3_u16, 8, 6];
        let point = |i: usize, x| graph.area.at(x, 1. - f64::from(samples[i]) / 10.);
        let trace = Trace::<3>::through(&[point(0, 0.)?, point(1, 0.5)?, point(2, 1.)?])?;
        let sample = Offer {
            action: Operation::Read(samples[1]),
            effect: "Read the second packet in ms.",
            ..readings
        };
        // Halfway through the recording is not halfway along the drawn line.
        let address = trace.line().nearest(point(1, 0.5)?)?.fraction;
        assert!(trace.line().at(0.5)?.point.distance(point(1, 0.5)?) > 1.);
        let pin = sample.on(trace.line(), address)?;
        assert_eq!(side_by_side.pick(pin.centre())?, readings);
        assert_eq!(pin.pick(Point::new(480., 60.), 1.), Some(&sample));
        assert_eq!(pin.offer.action, Operation::Read(8));
        assert_eq!(pin.offer.subject, graph.offer.subject);

        // Reuse the same viewport. The caller chooses both order and direction.
        let horizontal = Trace::<2>::through(&[[0., 0.7], [1., 0.7]])?;
        let stacked = station.unfold(horizontal.line(), [readings, terminal])?;
        assert_eq!(stacked.pick(caret)?, readings);
        let restored = stacked.resolve(terminal.subject).expect("same session");
        assert_eq!(restored.offer, terminal);
        let new_caret = Rows::new(&restored.area, 3)?.at(1, 0.8)?;
        assert_eq!(stacked.pick(new_caret)?, terminal);
        assert_eq!(new_caret, Point::new(480., 255.));
        Ok(())
    }
}

#[test]
fn exhaustion_leaves_the_current_space_usable() -> Result<(), Error> {
    fn descend(parent: &Place<'_, u8, ()>, seam: lorien::Line<'_>) -> Result<(), Error> {
        let depth = parent.area.depth();
        let choices = [
            Offer {
                subject: depth + 1,
                ..parent.offer
            },
            parent.offer,
        ];
        let next = parent.unfold(seam, choices);
        if depth == MAX_DEPTH {
            assert_eq!(next.err(), Some(Error::Depth));
            assert_eq!(parent.offer.subject, MAX_DEPTH);
            let centre = parent.area.at(0.5, 0.5)?;
            assert_eq!(parent.area.local(centre)?, Point::new(0.5, 0.5));
            return Ok(());
        }
        let space = next?;
        let [child, sibling] = space.children();
        descend(&child, seam)?;
        assert_eq!(space.pick(sibling.area.at(0.5, 0.5)?)?, sibling.offer);
        Ok(())
    }
    let page = Place {
        area: Area::rect(Point::default(), 1., 1.)?,
        offer: Offer {
            subject: 0,
            action: (),
            effect: "Divide.",
            help: "Keep the parent.",
        },
    };
    let seam = Trace::<2>::through(&[[0.5, 0.], [0.5, 1.]])?;
    descend(&page, seam.line())
}
