"""R58 add-on to key_replay.py. Count reverse column repeats on generated CSV.

The harness calls instrument(root, replace) after its own, builds once and
calls observe(binary). Each prompt action reports the bytes the row scanner
and the field matcher consumed, the grants and the file-cache fills.
Labels come from the generator and are cross-checked with the csv module.
No terminal or wall-clock measurement.
"""
import csv
import io
import os
import subprocess

# Counters live beside the trial so that the scan can reach them. The
# scanner and matcher report what they consumed, not what they were offered.
COUNT = "crate::pager::interaction::COLUMN_WORK[{}].fetch_add({}, std::sync::atomic::Ordering::Relaxed);"
TRIAL = r'''
pub(super) static COLUMN_WORK: [std::sync::atomic::AtomicU64; 3] =
    [const { std::sync::atomic::AtomicU64::new(0) }; 3];

impl Pager {
    pub(super) fn column_replay(&mut self, mode: &str) -> io::Result<()> {
        use std::sync::atomic::Ordering::Relaxed;
        let mut keys = Keys::new(self.search.keys);
        let mut work = Work::default();
        self.open_table()?;
        for key in b"Gl?" {
            let grid = self.grid.as_mut().unwrap();
            let mut turns = 0;
            while grid.busy {
                turns += 1;
                assert!(turns < 100_000);
                grid.advance(&mut self.inputs.docs[0], &mut self.top, self.size)?;
            }
            assert!(!self.key(*key, &mut keys, &mut work, None)?);
        }
        let field = self.grid.as_ref().unwrap().column();
        println!("column {} {} {} {}", field.index, field.row, field.end, field.restart);
        let rewrite = mode == "rewrite-column";
        let edits: &[u8] = if rewrite { b"\x06z" } else { b"\x06z\x10\x10\x10\x0e" };
        for &key in edits {
            for counter in &COLUMN_WORK {
                counter.store(0, Relaxed);
            }
            assert!(!self.key(key, &mut keys, &mut work, None)?);
            let mut ticks = 0;
            while self.search.active() {
                ticks += 1;
                assert!(ticks < 100_000, "unsettled search");
                let answer = self.search.tick(&mut self.inputs.docs, None, &mut || false)?;
                if rewrite && ticks == 1 {
                    assert!(self.search.active() && answer.is_none());
                    assert_eq!(COLUMN_WORK[0].load(Relaxed) + field.restart, 131072);
                    revise()?;
                }
                if let Some((hit, row)) = answer {
                    self.select_hit(hit, row)?;
                    let row = self.search.field_row.expect("row of a column hit");
                    println!("hit {} {} row {}", hit.start, hit.end, row);
                }
            }
            println!(
                "action {} scan {} match {} grants {} ticks {} msg {}",
                key,
                COLUMN_WORK[0].load(Relaxed),
                COLUMN_WORK[1].load(Relaxed),
                COLUMN_WORK[2].load(Relaxed),
                ticks,
                self.search.message
            );
        }
        Ok(())
    }
}
'''


def instrument(root, replace):
    fields = root / "src/pager/search/fields.rs"
    grant = "let mut grant = 4 * LIMIT;"
    replace(fields, grant, grant + " " + COUNT.format(2, 1))
    matched = 'grant -= usize::try_from(matcher.offset() - before).expect("one window");'
    replace(fields, matched, COUNT.format(1, "matcher.offset() - before") + " " + matched)
    scanned = "grant -= len - input.len();"
    replace(fields, scanned, COUNT.format(0, "(len - input.len()) as u64") + " " + scanned)
    with (root / "src/pager/interaction.rs").open("a") as out:
        has_restart = "pub restart: u64" in (root / "src/pager/search.rs").read_text()
        out.write(TRIAL if has_restart else TRIAL.replace("field.restart", "0"))


GRANT = 65536
# Name, approximate size and filler bytes in the selected column.
SHAPES = [("long rows", 128 << 10, 4096), ("short rows", 1 << 20, 4)]


def fixture(size, fill):
    """Three columns with the second selected. Return the bytes and one label
    per row: start, selected field start and end, payload length, quoted
    and the hit position or None."""
    def build(count, hits):
        out, rows = bytearray(), []
        for i in range(count):
            start = len(out)
            out += b"z%d," % i
            field = len(out)
            body = b"a" * (fill + i % 7)
            mark = b"z" if i in hits else b"y"
            quoted = i % 3 == 1
            # A doubled quote and a line break inside the quoted field.
            out += b'"' + body + b'""b\nc' + mark + b'"' if quoted else body + mark
            end = len(out)
            hit = end - 1 - quoted if i in hits else None
            rows.append((start, field, end, end - field - 2 * quoted, quoted, hit))
            out += b',"z ""q""\nz"\n' if i % 2 else b",tz\n"
        return bytes(out), rows

    count = 12
    while len(build(count, ())[0]) < size:
        count += max(1, count // 8)
    # Clustered near the end. The last row holds only distractors.
    data, rows = build(count, {count - n for n in (2, 3, 4, 6, 9)})
    parsed = list(csv.reader(io.StringIO(data.decode(), newline="")))
    assert len(parsed) == count and all(len(row) == 3 for row in parsed)
    for (start, field, end, payload, quoted, hit), cells in zip(rows, parsed, strict=True):
        assert payload == len(cells[1]) + quoted and "z" in cells[0] and "z" in cells[2]
        assert (cells[1].count("z"), cells[1][-1]) == ((1, "z") if hit else (0, "y"))
        assert hit is None or data[hit:hit+1] == b"z" and field < hit < end
    return data, rows


def reverse(rows, size, bound):
    """A reverse search for starts below bound replays every row from zero."""
    scan = next((row[0] for row in rows if row[0] >= bound), size)
    matched = sum(row[3] for row in rows if row[1] < bound)
    return scan, matched, max((row for row in rows if row[5] is not None and row[5] < bound),
                              key=lambda row: row[5])


def forward(rows, size, current):
    """A forward repeat starts at the row of the current hit."""
    first = rows.index(current)
    last = next(i for i in range(first + 1, len(rows)) if rows[i][5] is not None)
    after = rows[last + 1][0] if last + 1 < len(rows) else size
    matched = sum(row[3] for row in rows[first:last + 1] if row[2] > current[5] + 1)
    return after - current[0], matched, rows[last]


def expected(data, rows):
    """Key, scan bytes, matched bytes, row label and status for each action."""
    out = [(6, 0, 0, None, "")]
    scan, matched, row = reverse(rows, len(data), rows[-1][2] + 1)
    out.append((ord("z"), scan, matched, row, "column match"))
    for _ in range(3):
        scan, matched, row = reverse(rows, len(data), row[5])
        out.append((16, scan, matched, row, "column match"))
    scan, matched, row = forward(rows, len(data), row)
    out.append((14, scan, matched, row, "column match"))
    return out


def check(name, trace, data, rows):
    fills, hit, visited, actions = [], None, [], iter(expected(data, rows))
    restart = None
    for line in trace.splitlines():
        words = line.split()
        if words[0] == "stamp":
            continue
        if words[0] == "fill":
            fills.append(int(words[1]))
        elif words[0] == "column":
            index, row, end, restart = map(int, words[1:])
            assert (index, row, end) == (1, rows[-1][0], rows[-1][2])
            assert restart in (r[0] for r in rows)
            prefix = sum(r[3] for r in rows if r[0] < restart)
            print(name, "restart", restart, "prefix payload", prefix)
            fills.clear()  # Exclude navigation and prompt setup.
        elif words[0] == "hit":
            assert hit is None, line
            hit = tuple(map(int, (words[1], words[2], words[4])))
        elif words[0] == "action":
            key, scan, matched, row, status = next(actions)
            got = dict(zip(words[2:10:2], map(int, words[3:10:2]), strict=True))
            assert (int(words[1]), line.partition(" msg ")[2]) == (key, status), (line, key, status)
            # Exact span, then the start of the logical row, in order.
            assert hit == (row and (row[5], row[5] + 1, row[0])), (line, hit, row)
            # Start from the full replay reference. Only a hit in the
            # suffix can save the earlier rows and their selected payloads.
            if key in (ord("z"), 16) and row[0] >= restart:
                scan -= restart
                matched -= prefix
            assert got["scan"] == scan, (line, scan)
            # A reverse repeat may stop one byte early in the field holding
            # its bound, if a grant ends exactly there. Forward is exact.
            assert matched - got["match"] in ((0, 1) if key == 16 else (0,)), (line, matched)
            assert got["grants"] == got["ticks"] >= -(-(scan + got["match"]) // GRANT), line
            print(name, len(data), "key", key, "scan", scan, "match", got["match"],
                  "grants", got["grants"], "fills", len(fills), sum(fills), "hit", hit)
            if row:
                visited.append(row)
            fills, hit = [], None
        else:
            raise AssertionError(line)
    assert next(actions, None) is None and hit is None, "missing actions"
    # Two simple alternatives the labels reject. A raw byte search meets a
    # distractor first. A physical line start is not the row of a hit
    # inside a multiline field.
    bound = rows[-1][2] + 1
    assert data.rindex(b"z", 0, bound) not in (row[5] for row in rows)
    assert any(data.rindex(b"\n", 0, row[5]) + 1 != row[0] for row in visited)
    # Three strictly earlier occurrences, followed by one reversal.
    assert [row[5] for row in visited] == sorted((row[5] for row in visited[:4]), reverse=True) + [visited[2][5]]


def observe(binary):
    path = binary.parent / "fixture.csv"
    for name, size, fill in SHAPES:
        data, rows = fixture(size, fill)
        path.write_bytes(data)
        trace = subprocess.check_output([binary, "--no-config", "--paging=always", path],
                                        env=dict(os.environ, REPLAY="column"),
                                        text=True, timeout=10)
        check(name, trace, data, rows)
