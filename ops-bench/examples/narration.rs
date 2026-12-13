//! B5 nonvisual worked example. The R52 header and cells come from pinned
//! Git. The phrases, view orders, playback and speech events are simulated.
use ops_bench::{
    Investigation,
    source::{Citation, REV},
};
use std::io;

const R52: &str = "docs/research/membership.md";
const PAIRED: usize = 2;
const SHARED: usize = 4;

/// A stable reference to one published cell, independent of any view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Mark {
    revision: &'static str,
    path: &'static str,
    line: usize,
    column: usize,
}

const fn mark(line: usize, column: usize) -> Mark {
    Mark {
        revision: REV,
        path: R52,
        line,
        column,
    }
}

type Item = [Mark; 2];

/// The trimmed cell under a mark, read from the cited table only.
fn cell<'a>(table: &Citation<'a>, at: Mark) -> &'a str {
    assert_eq!((at.revision, at.path), (table.revision, table.path));
    let line = table
        .text
        .lines()
        .nth(at.line - table.first)
        .expect("cited row");
    line.split('|')
        .map(str::trim)
        .nth(at.column + 1)
        .expect("cited column")
}

/// Elapsed time before any parenthesised CPU figure, in hundredths of a millisecond.
fn hundredths(cell: &str) -> i32 {
    let elapsed = cell.split_once(" (").map_or(cell, |(elapsed, _)| elapsed);
    let (whole, part) = elapsed.split_once('.').expect("two decimals");
    assert_eq!(part.len(), 2, "{cell}");
    whole.parse::<i32>().expect("ms") * 100 + part.parse::<i32>().expect("ms")
}

/// CPU in the same cell, if published. Nothing else stands in for it.
fn cpu(cell: &str) -> Option<&str> {
    cell.split_once(" (")
        .and_then(|(_, cpu)| cpu.strip_suffix(')'))
}

/// Playback over one selected item. Events carry the selection they belong to.
struct Playback {
    item: Item,
    generation: u32,
    word: usize,
    paused: bool,
}

impl Playback {
    const fn select(&mut self, item: Item) {
        self.item = item;
        self.seek(0);
    }

    /// A pending event from before the seek can no longer move the cursor.
    const fn seek(&mut self, word: usize) {
        self.generation += 1;
        self.word = word;
    }

    fn reached(&mut self, generation: u32, item: Item, word: usize) -> Result<(), &'static str> {
        if (generation, item) != (self.generation, self.item) {
            return Err("stale utterance");
        }
        if self.paused {
            return Err("paused");
        }
        self.word = word;
        Ok(())
    }
}

fn playback(flat: Item, nested: Item) {
    let mut player = Playback {
        item: flat,
        generation: 1,
        word: 0,
        paused: false,
    };
    assert_eq!(player.reached(1, flat, 4), Ok(()));
    player.paused = true;
    assert_eq!(player.reached(1, flat, 5), Err("paused"));
    assert_eq!(player.word, 4);
    player.seek(2);
    assert!(player.paused);
    player.paused = false;
    assert_eq!(player.reached(1, flat, 6), Err("stale utterance"));
    assert_eq!((player.item, player.word), (flat, 2));
    assert_eq!(player.reached(2, flat, 3), Ok(()));
    player.select(nested);
    assert_eq!(player.reached(2, flat, 6), Err("stale utterance"));
    assert_eq!(player.reached(3, flat, 1), Err("stale utterance"));
    assert_eq!((player.item, player.word), (nested, 0));
    assert_eq!(player.reached(3, nested, 1), Ok(()));
    player.select(flat);
    assert_eq!(player.reached(2, flat, 7), Err("stale utterance"));
    assert_eq!((player.item, player.word), (flat, 0));
}

fn main() -> io::Result<()> {
    Investigation::Membership.read(|account| {
        let published = account.measurements.expect("R52 tables");
        let table = published.table;
        let notes = published.terminal;
        let mut units = notes.text.lines().skip(45 - notes.first);
        assert_eq!(
            units.next(),
            Some("Median ms from Enter to settled page. Parentheses give summed owner and")
        );
        assert!(units.next().expect("units").starts_with("renderer CPU ms."));
        assert_eq!((table.revision, table.path), (REV, R52));
        let name = |column| cell(&table, mark(table.first, column));
        assert_eq!((name(PAIRED), name(SHARED)), ("Paired", "Shared"));
        assert_eq!(cell(&table, mark(55, 0)), "128 flat objects per line");
        assert_eq!(cell(&table, mark(56, 0)), "Nested, false projection");

        let change = |[subject, against]: Item| {
            hundredths(cell(&table, subject)) - hundredths(cell(&table, against))
        };
        // Phrases are authored for this observation and its reversal only.
        // Both names and the direction follow the ordered marks.
        let words = |[subject, against]: Item| {
            assert_eq!(subject.line, against.line);
            let delta = change([subject, against]);
            let (intro, amount) = match (subject.line, delta.abs()) {
                (55, 253) => (
                    "With flat objects,",
                    "settled the page about two and a half milliseconds",
                ),
                (56, 128) => (
                    "With nested objects,",
                    "settled the page about one and a quarter milliseconds",
                ),
                _ => panic!("no wording for this result"),
            };
            let direction = if delta < 0 { "faster" } else { "slower" };
            [
                intro,
                name(subject.column),
                amount,
                direction,
                "than",
                name(against.column),
            ]
        };
        let flat = [mark(55, SHARED), mark(55, PAIRED)];
        let nested = [mark(56, SHARED), mark(56, PAIRED)];
        assert_eq!((change(flat), change(nested)), (-253, 128));
        for (item, forward, reverse, paired_cpu) in [
            (flat, "faster", "slower", "13.54"),
            (nested, "slower", "faster", "13.60"),
        ] {
            let [shared, paired] = item;
            let swap = [paired, shared];
            assert_eq!(change(swap), -change(item));
            assert_eq!(&words(item)[3..], &[forward, "than", "Paired"]);
            assert_eq!(&words(swap)[3..], &[reverse, "than", "Shared"]);
            assert_eq!((words(item)[1], words(swap)[1]), ("Shared", "Paired"));
            assert_eq!(cpu(cell(&table, paired)), Some(paired_cpu));
            assert_eq!(cpu(cell(&table, shared)), None);
        }

        // A selection in the reordered table highlights the same marks elsewhere.
        let text = [flat, nested];
        let mut table_view = text;
        table_view.sort_unstable_by_key(|&marks| -change(marks));
        let mut graph = text;
        graph.sort_unstable_by_key(|&marks| -change(marks).abs());
        let chosen = table_view[0];
        let highlight = |view: [Item; 2]| view.iter().position(|&item| item == chosen);
        assert_eq!(
            [text, table_view, graph].map(highlight),
            [Some(1), Some(0), Some(1)]
        );
        assert_eq!(
            words(chosen),
            [
                "With nested objects,",
                "Shared",
                "settled the page about one and a quarter milliseconds",
                "slower",
                "than",
                "Paired",
            ]
        );
        playback(flat, chosen);
        Ok(())
    })
}
