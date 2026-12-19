//! Run with `cargo test --locked --offline -p lorien-components --test navigation_trial`.
//! The host owns the command and provides permitted choices. The small
//! route holds only stable addresses and private return places.
#[path = "navigation_trial/route.rs"]
mod route;

use lorien::{Area, Point};
use lorien_components::Rows;
use route::{
    Refusal::{self, Full, Home, Stale, Unavailable},
    Route,
    Step::{Back, Enter},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Change(u16, char);

const A: Change = Change(17, 'A');
const B: Change = Change(17, 'B');
const NEW: Change = Change(18, 'B');

#[test]
fn choosing_again_before_arrival_replaces_the_first_choice() -> Result<(), Refusal> {
    let mut route = Route::new(A);
    route.begin(1, Enter { to: B, leaving: 42 })?;
    route.begin(
        2,
        Enter {
            to: NEW,
            leaving: 53,
        },
    )?;
    assert_eq!(route.arrive(1, |_| true), Err(Stale));
    assert_eq!(route.here(), A);
    assert_eq!(route.arrive(2, |target| target == NEW)?, NEW);
    assert_eq!(route.begin(3, Back)?, A);
    route.arrive(3, |_| true)?;
    // Extra Back at home before the editor mounts must not eat its focus.
    assert_eq!(route.begin(4, Back), Err(Home));
    assert_eq!(route.restore(3), Some(53));
    Ok(())
}

// The host resolves an ordinal now, then rechecks exactly this address
// in its permitted results at arrival. No page is retained by the route.
fn unique<D: Eq>(page: &[D], target: &D) -> bool {
    page.iter().filter(|&item| item == target).count() == 1
}

fn pick<D: Copy>(page: &[D], pointer: Point) -> Result<D, Refusal> {
    let area = Area::rect(Point::default(), 320., 240.).map_err(|_| Unavailable)?;
    let rows = Rows::new(&area, page.len()).map_err(|_| Unavailable)?;
    let i = rows.pick(pointer).map_err(|_| Unavailable)?;
    page.get(i).copied().ok_or(Unavailable)
}

#[test]
fn second_on_seventeen_is_now_third_and_still_the_same_change() -> Result<(), Refusal> {
    let before = [A, B];
    let after = [NEW, A, B];
    let mut route = Route::new(A);
    route.begin(
        1,
        Enter {
            to: before[1],
            leaving: (),
        },
    )?;
    // Replaying either the ordinal or the hit would silently choose A.
    let pointer = Point::new(160., 144.);
    assert_eq!(pick(&before, pointer)?, B);
    assert_eq!(pick(&after, pointer)?, A);
    assert_eq!(after[1], A);
    assert_eq!(route.arrive(1, |d| unique(&after, &d))?, after[2]);
    assert_eq!(route.here(), B);
    Ok(())
}

#[test]
fn missing_ambiguous_or_revoked_targets_cannot_redirect_the_journey() -> Result<(), Refusal> {
    let mut route = Route::new(A);
    let choice = Enter { to: B, leaving: 72 };
    for (i, page) in [(1, &[NEW, A][..]), (2, &[NEW, B, B]), (3, &[])] {
        route.begin(i, choice)?;
        assert_eq!(route.arrive(i, |d| unique(page, &d)), Err(Unavailable));
        assert_eq!(route.arrive(i, |_| true), Err(Stale));
        assert_eq!(route.here(), A);
    }
    route.begin(4, choice)?;
    route.arrive(4, |d| unique(&[A, B], &d))?;
    route.begin(5, Back)?;
    assert_eq!(route.arrive(5, |d| unique(&[NEW, B], &d)), Err(Unavailable));
    assert_eq!(route.restore(5), None);
    assert_eq!(route.here(), B);
    assert_eq!(route.begin(6, Back)?, A);
    route.arrive(6, |d| unique(&[A, B], &d))?;
    assert_eq!(route.restore(6), Some(72));
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum View {
    Recording,
    Parts(u8),
    Read(u8),
}

use View::{Parts, Read, Recording};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Focus {
    Command { anchor: u16, head: u16 },
    ReadLine,
    Help,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Place {
    sample: u8,
    focus: Focus,
    scroll: u16,
}

const DRAFT: Place = Place {
    sample: 2,
    focus: Focus::Command {
        anchor: 10,
        head: 5,
    },
    scroll: 72,
};
const LINE: Place = Place {
    focus: Focus::ReadLine,
    ..DRAFT
};

// Only the host has mutable text. Its 12-byte ASCII fixture can be edited
// in place. No text allocation or offset convention crosses into Route.
struct Editor {
    command: [u8; 12],
    place: Place,
}

impl Editor {
    const fn open() -> Self {
        Self {
            command: *b"play block 2",
            place: Place { sample: 4, ..DRAFT },
        }
    }

    fn type_over_selection(&mut self) {
        let Focus::Command { anchor, head } = self.place.focus else {
            panic!("the command lost focus");
        };
        assert!(head < anchor, "the lower end should move");
        self.command[usize::from(head)..usize::from(anchor)].copy_from_slice(b"intro");
        self.place.focus = Focus::Command {
            anchor: 10,
            head: 10,
        };
    }
}

#[derive(Clone, Copy)]
enum Input {
    Pointer,
    Keyboard,
    Program,
}

impl Input {
    fn choose<D: Copy + Eq>(self, page: &[D; 2], named: D) -> Result<D, Refusal> {
        let chosen = match self {
            Self::Pointer => pick(page, Point::new(150., 162.))?,
            Self::Keyboard => {
                // Tab from the first focus stop and activate.
                let mut order = page.iter();
                order.next();
                *order.next().ok_or(Unavailable)?
            }
            Self::Program => named,
        };
        unique(page, &chosen).then_some(chosen).ok_or(Unavailable)
    }
}

#[test]
fn inspect_unfold_cross_and_retrace() -> Result<(), Refusal> {
    for input in [Input::Pointer, Input::Keyboard, Input::Program] {
        for reduced in [false, true] {
            let mut route = Route::new(Recording);
            let mut editor = Editor::open();
            // Inspection changes the sample within the same recording.
            let sample = input.choose(&[4, 2], 2)?;
            editor.place.sample = sample;
            assert_eq!(route.here(), Recording);
            let mut intent = 0;
            for (source, page, target) in [
                (Recording, [Recording, Parts(sample)], Parts(2)),
                (Parts(2), [Recording, Read(sample)], Read(2)),
            ] {
                intent += 1;
                let to = input.choose(&page, target)?;
                route.begin(
                    intent,
                    Enter {
                        to,
                        leaving: editor.place,
                    },
                )?;
                if !reduced {
                    assert_eq!(route.here(), source);
                    assert_eq!(route.restore(intent), None);
                }
                assert_eq!(route.arrive(intent, |d| unique(&page, &d))?, target);
                editor.place = LINE;
            }
            assert_eq!(route.here(), Read(2));
            editor.place = Place {
                sample: 4,
                focus: Focus::Help,
                scroll: 0,
            };
            for (target, expected) in [(Parts(2), LINE), (Recording, DRAFT)] {
                intent += 1;
                assert_eq!(route.begin(intent, Back)?, target);
                if !reduced {
                    assert_ne!(route.here(), target);
                    assert_eq!(route.restore(intent), None);
                }
                assert_eq!(route.arrive(intent, |d| d == target)?, target);
                editor.place = route.restore(intent).expect("return to the prior visit");
                assert_eq!(editor.place, expected);
                assert_eq!(route.restore(intent), None);
            }
            assert_eq!(route.begin(intent + 1, Back), Err(Home));
            assert_eq!(editor.command, *b"play block 2");
            editor.type_over_selection();
            assert_eq!(editor.command, *b"play intro 2");
        }
    }
    Ok(())
}

#[test]
fn newer_input_before_or_after_landing_wins() -> Result<(), Refusal> {
    for focus in [
        None,
        Some(Focus::Command { anchor: 4, head: 4 }),
        Some(Focus::Help),
    ] {
        for landed in [false, true] {
            let mut editor = Editor::open();
            let mut route = Route::new(Recording);
            route.begin(
                1,
                Enter {
                    to: Parts(2),
                    leaving: editor.place,
                },
            )?;
            route.arrive(1, |_| true)?;
            route.begin(2, Back)?;
            if landed {
                route.arrive(2, |_| true)?;
            }
            if let Some(new_focus) = focus {
                editor.place.focus = new_focus;
            } else {
                editor.type_over_selection();
            }
            let newer = editor.place;
            route.intervene();
            assert_eq!(route.arrive(2, |_| true), Err(Stale));
            if let Some(place) = route.restore(2) {
                editor.place = place;
            }
            assert_eq!(editor.place, newer);
            assert_eq!(
                editor.command,
                if focus.is_none() {
                    *b"play intro 2"
                } else {
                    *b"play block 2"
                }
            );
            assert_eq!(route.here(), if landed { Recording } else { Parts(2) });
            if !landed {
                route.begin(3, Back)?;
                route.arrive(3, |_| true)?;
                if let Some(place) = route.restore(3) {
                    editor.place = place;
                }
                assert_eq!(editor.place, newer, "retry restored a superseded selection");
            }
        }
    }
    Ok(())
}

#[test]
fn interruption_preserves_history_and_late_focus_cannot_take_the_next_return() -> Result<(), Refusal>
{
    let mut route = Route::new(Recording);
    let unfold = Enter {
        to: Parts(2),
        leaving: DRAFT,
    };
    route.begin(1, unfold)?;
    route.cancel(1);
    assert_eq!(route.arrive(1, |_| true), Err(Stale));
    assert_eq!(route.begin(2, Back), Err(Home));
    route.begin(3, unfold)?;
    route.arrive(3, |_| true)?;
    route.begin(4, Back)?;
    route.cancel(4);
    assert_eq!(route.arrive(4, |_| true), Err(Stale));
    assert_eq!(route.here(), Parts(2));
    route.begin(5, Back)?;
    route.arrive(5, |_| true)?;
    route.begin(
        6,
        Enter {
            to: Parts(2),
            leaving: LINE,
        },
    )?;
    route.arrive(6, |_| true)?;
    route.begin(7, Back)?;
    route.arrive(7, |_| true)?;
    assert_eq!(route.restore(5), None);
    assert_eq!(route.restore(7), Some(LINE));
    Ok(())
}

#[test]
fn reversing_a_preview_keeps_the_prior_landing_but_a_new_edit_consumes_it() -> Result<(), Refusal> {
    let mut route = Route::new(Recording);
    let unfold = Enter {
        to: Parts(2),
        leaving: DRAFT,
    };
    route.begin(1, unfold)?;
    route.arrive(1, |_| true)?;
    route.begin(2, Back)?;
    route.cancel(1); // A delayed reversal for an older move.
    route.arrive(2, |_| true)?;
    route.begin(3, unfold)?;
    assert_eq!(route.restore(2), None);
    route.cancel(3);
    assert_eq!(route.arrive(3, |_| true), Err(Stale));
    assert_eq!(route.restore(2), Some(DRAFT));
    route.begin(4, unfold)?;
    route.arrive(4, |_| true)?;
    route.begin(5, Back)?;
    route.arrive(5, |_| true)?;
    route.intervene();
    assert_eq!(route.restore(5), None);
    Ok(())
}

#[test]
fn one_flick_stops_and_a_fresh_push_resolves_the_same_point_again() -> Result<(), Refusal> {
    let mut route = Route::new(Recording);
    let pointer = Point::new(100., 160.);
    let first = pick(&[Recording, Parts(2)], pointer)?;
    route.begin(
        1,
        Enter {
            to: first,
            leaving: DRAFT,
        },
    )?;
    assert_eq!(route.arrive(1, |_| true)?, Parts(2));
    let onward = Enter {
        to: pick(&[Recording, Read(2)], pointer)?,
        leaving: LINE,
    };
    // The host labels the tail with the original intent. No clock here.
    assert_eq!(route.begin(1, onward), Err(Stale));
    assert_eq!(route.arrive(1, |_| true), Err(Stale));
    assert_eq!(route.here(), Parts(2));
    route.begin(2, onward)?;
    assert_eq!(route.begin(1, onward), Err(Stale));
    assert_eq!(route.arrive(2, |_| true)?, Read(2));
    assert_eq!(
        pick(&[Recording], Point::new(f64::NAN, 0.)),
        Err(Unavailable)
    );
    assert_eq!(pick::<View>(&[], pointer), Err(Unavailable));
    Ok(())
}

#[test]
fn a_loop_is_a_sequence_of_visits_and_full_history_never_evicts_home() -> Result<(), Refusal> {
    let mut route = Route::new(Recording);
    for i in 1..=31 {
        let to = if i % 2 == 1 { Parts(2) } else { Recording };
        route.begin(i, Enter { to, leaving: i })?;
        route.arrive(i, |_| true)?;
    }
    assert_eq!(
        route.begin(
            32,
            Enter {
                to: Recording,
                leaving: 32
            }
        ),
        Err(Full)
    );
    assert_eq!(route.here(), Parts(2));
    for i in (1..=31).rev() {
        let intent = 64 - i;
        route.begin(intent, Back)?;
        route.arrive(intent, |_| true)?;
        assert_eq!(route.restore(intent), Some(i));
    }
    assert_eq!(route.here(), Recording);
    assert_eq!(route.begin(64, Back), Err(Home));
    Ok(())
}
