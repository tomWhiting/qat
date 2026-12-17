// Within VI uses the same column folds as V. Each address is a native
// UTF-16 offset. Only the soft line breaks depend on the window.
#[path = "../../kernel/lib.rs"]
pub mod kernel;
use ink::{BLUE, Cell, Glyph, SLATE, TEXT, tint};
use kernel::{Kernel, Scene, ink, mix, smooth};
use std::cell::RefCell;

fn step(z: f32, a: f32, b: f32) -> f32 {
    smooth(((z - a) / (b - a)).clamp(0., 1.))
}

const BREAK: u32 = u32::MAX;
const SPACE: u32 = BREAK - 1;
const TAB: u32 = BREAK - 2;

#[derive(Default, Clone, Copy)]
struct Unit {
    at: usize,
    glyph: u32,
    found: bool,
    x: f32,
    width: f32,
}

#[derive(Default)]
struct Line {
    first: usize,
    end: usize,
    width: f32,
    paragraph: usize,
    left: f32,
    mid: f32,
    scale: f32,
}

#[derive(Default)]
#[expect(
    clippy::disallowed_types,
    reason = "One compact address and advance per grapheme, one record per wrapped row and a shared mask atlas"
)]
struct Page {
    glyphs: Vec<Glyph>,
    units: Vec<Unit>,
    lines: Vec<Line>,
    len: usize,
    font: f32,
    pitch: f32,
    pad: f32,
    column: f32,
}
impl Page {
    fn at(&self, i: usize) -> usize {
        self.units.get(i).map_or(self.len, |g| g.at)
    }
    fn row(&self, offset: usize) -> usize {
        self.lines
            .partition_point(|line| self.at(line.first) <= offset)
            .saturating_sub(1)
    }
    fn x(&self, row: usize, offset: usize) -> f32 {
        let l = &self.lines[row];
        let run = &self.units[l.first..l.end];
        run.get(run.partition_point(|g| g.at < offset))
            .map_or(l.width, |g| g.x)
    }
    fn pick(&self, row: usize, x: f32) -> usize {
        let l = &self.lines[row];
        let run = &self.units[l.first..l.end];
        let mut i = run.partition_point(|g| g.x + g.width * 0.5 <= x);
        // The shared offset after a soft break belongs to the next line.
        if i == run.len() && i > 0 && l.end < self.units.len() && self.units[l.end].glyph != BREAK {
            i -= 1;
        }
        self.at(l.first + i)
    }
    fn wrap(&mut self, len: usize, width: f32, font: f32, space: f32) {
        self.len = len;
        self.font = font;
        self.pitch = (font * 1.61).round();
        self.pad = self.pitch;
        self.column = (width - 2. * font).max(font).min(font * 39.);
        self.lines.clear();
        let mut first = 0;
        let mut paragraph = 0;
        loop {
            let mut i = first;
            let mut x = 0.;
            let mut boundary = None;
            while i < self.units.len() {
                let u = &mut self.units[i];
                if u.glyph == BREAK {
                    break;
                }
                let advance = match u.glyph {
                    SPACE => space,
                    TAB => 4. * space - x % (4. * space),
                    id => self.glyphs[id as usize].width * font,
                };
                if i > first && x + advance > self.column {
                    if let Some((end, w)) = boundary {
                        i = end;
                        x = w;
                    }
                    break;
                }
                u.x = x;
                u.width = advance;
                x += advance;
                i += 1;
                if u.glyph == SPACE || u.glyph == TAB {
                    boundary = Some((i, x))
                }
            }
            self.lines.push(Line {
                first,
                end: i,
                width: x,
                paragraph,
                ..Line::default()
            });
            if i == self.units.len() {
                break;
            }
            first = i;
            if self.units[i].glyph == BREAK {
                first += 1;
                paragraph += 1;
            }
        }
    }

    fn project(&mut self, width: f32, height: f32, scroll: f32, z: f32) {
        let groups = self.lines.last().unwrap().paragraph as f32 + 1.;
        let pitch = (height * 0.9 / self.lines.len() as f32).min(13.);
        let group_pitch = (height * 0.8 / groups).min(36.);
        let center = height * 0.5;
        let count = self.lines.len() as f32;
        let open = step(z, 0., 0.6);
        let split = step(z, 0.24, 1.);
        let read = step(z, 1., 2.);
        let span = mix(0.8, 1., read);
        for (i, line) in self.lines.iter_mut().enumerate() {
            let group = (line.paragraph as f32 - (groups - 1.) * 0.5) * group_pitch;
            let row = (i as f32 - (count - 1.) * 0.5) * pitch;
            let overview = center + mix(group * open, row, split);
            let near = self.pad + (i as f32 + 0.5) * self.pitch - scroll;
            line.mid = mix(overview, near, read);
            line.scale = mix(12. / line.width.max(1.), span, split);
            let len = line.width * line.scale;
            line.left = mix(
                (width - len) * 0.5,
                (width - self.column * span) * 0.5,
                split,
            );
        }
    }

    fn paint(&self, canvas: &mut Scene, frame: Frame) {
        let Frame {
            scale,
            z,
            selection,
            caret,
            focus,
        } = frame;
        let read = step(z, 1., 2.);
        let gaps = step(read, 0., 0.30);
        let seams = step(read, 0.23, 0.58);
        let lift = step(read, 0.50, 1.);
        let held = self.row(caret);
        let pitch = self.pitch * scale;
        let half = scale
            * mix(
                6.,
                (canvas.height as f32 / self.lines.len() as f32 / scale * 0.31).clamp(0.5, 1.25),
                step(z, 0., 0.9),
            );
        let height = canvas.height as f32;
        let row_end = self
            .lines
            .partition_point(|l| l.mid * scale < height + pitch);
        let row_start = self.lines.partition_point(|l| l.mid * scale < -pitch);
        let mut point = false;
        for i in row_start..row_end {
            let row = &self.lines[i];
            let left = row.left * scale;
            let y = row.mid * scale;
            let k = row.scale * scale;
            let right = left + row.width * k;
            let a = self.at(row.first);
            let b = self.at(row.end);
            if z == 2. {
                if selection.is_empty() && i == held {
                    canvas.rect(
                        left - 9. * scale,
                        left + (self.column + 9.) * scale,
                        y - pitch / 2.,
                        y + pitch / 2.,
                        [21., 30., 37.],
                    );
                } else if selection.start
                    < self.at(self.lines.get(i + 1).map_or(row.end, |l| l.first))
                    && selection.end > a
                {
                    let x1 = left + self.x(i, selection.start) * k;
                    let x2 = if selection.end > b
                        && self.units.get(row.end).is_some_and(|u| u.glyph == BREAK)
                    {
                        right + scale * 6.
                    } else {
                        left + self.x(i, selection.end) * k
                    };
                    canvas.rect(x1, x2, y - pitch / 2., y + pitch / 2., [35., 73., 101.]);
                }
            }
            if row.first == row.end {
                continue;
            }
            let found = self.units[row.first..row.end].iter().any(|u| u.found);
            let ink = tint(
                BLUE,
                if found {
                    [255., 194., 101.]
                } else if i == held {
                    BLUE
                } else {
                    SLATE
                },
                step(z, 0.12, 1.),
            );
            canvas.accent = if z < 2. && selection.start < b && selection.end > a {
                Some((
                    left + self.x(i, selection.start) * k,
                    left + self.x(i, selection.end) * k,
                    step(z, 0.3, 0.85),
                ))
            } else {
                None
            };
            if read == 0. {
                canvas.bar(left, right, y, half, ink);
                point = true;
                continue;
            }
            let size = self.font * k;
            let color = tint(ink, TEXT, step(read, 0.36, 0.88));
            for u in &self.units[row.first..row.end] {
                let x = left + u.x * k;
                let w = u.width * k;
                if u.found && z == 2. && (u.at < selection.start || u.at >= selection.end) {
                    canvas.rect(
                        x,
                        x + w,
                        y - pitch * 0.43,
                        y + pitch * 0.43,
                        [90., 67., 26.],
                    );
                }
                if u.glyph >= TAB {
                    if gaps < 1. {
                        canvas.rect(
                            x + w * gaps * 0.5,
                            x + w * (1. - 0.5 * gaps),
                            y - half,
                            y + half,
                            color,
                        );
                    }
                } else {
                    let inset = w.min(size * 0.65) * 0.135 * seams;
                    canvas.glyph(
                        u.glyph,
                        Cell {
                            left: x + inset,
                            right: x + w - inset,
                            x,
                            y,
                            size,
                            half,
                            lift,
                            ink: color,
                            share: Default::default(),
                        },
                    )
                }
            }
        }
        canvas.accent = None;
        if !point && read == 0. {
            let x = canvas.width as f32 * 0.5;
            canvas.bar(x - 6. * scale, x + 6. * scale, height * 0.5, half, BLUE);
        }
        if focus && z == 2. && selection.is_empty() {
            let l = &self.lines[held];
            let x = ((l.left + self.x(held, caret)) * scale).round();
            let y = l.mid * scale;
            canvas.rect(
                x,
                x + (1.65 * scale).round().max(1.),
                y - pitch * 0.4,
                y + pitch * 0.4,
                BLUE,
            );
        }
    }
}
struct Frame {
    scale: f32,
    z: f32,
    selection: std::ops::Range<usize>,
    caret: usize,
    focus: bool,
}

struct Work {
    page: Page,
    kernel: Kernel,
    mask: [u8; 256 * 128],
}
thread_local! {
    static WORK:RefCell<Work>=RefCell::new(Work{
        page:Page::default(),kernel:Kernel::default(),mask:[0;256*128]
    });
}
// The host fills a fixed buffer before calling glyph, and blits each returned
// RGBA frame before changing the document. No foreign pointer enters Rust.
#[unsafe(no_mangle)]
pub extern "C" fn mask() -> *mut u8 {
    WORK.with_borrow_mut(|w| w.mask.as_mut_ptr())
}
#[unsafe(no_mangle)]
pub extern "C" fn glyph(width: f32) -> u32 {
    WORK.with_borrow_mut(|w| {
        let id = w.page.glyphs.len();
        w.page
            .glyphs
            .push(Glyph::cut(&w.mask, 256, 64., 16., 64., width));
        id as u32
    })
}
#[unsafe(no_mangle)]
pub extern "C" fn reset(clear: bool) {
    WORK.with_borrow_mut(|w| {
        w.page.units.clear();
        if clear {
            w.kernel.invalidate();
            w.page.glyphs.clear();
        }
    })
}
#[unsafe(no_mangle)]
pub extern "C" fn unit(at: usize, glyph: u32) {
    WORK.with_borrow_mut(|w| {
        w.page.units.push(Unit {
            at,
            glyph,
            ..Unit::default()
        })
    })
}
// The host appends the newly segmented paragraphs after the old index.
// Reuse the tail in place. Its offsets move, its grapheme boundaries hold.
#[unsafe(no_mangle)]
pub extern "C" fn splice(start: usize, end: usize, shift: isize, appended: usize) {
    WORK.with_borrow_mut(|w| {
        let units = &mut w.page.units;
        let old = units.len() - appended;
        let from = units[..old].partition_point(|u| u.at < start);
        let to = units[..old].partition_point(|u| u.at < end);
        units.drain(from..to);
        units[from..].rotate_right(appended);
        for u in &mut units[from + appended..] {
            u.at = u.at.saturating_add_signed(shift);
        }
    })
}
#[unsafe(no_mangle)]
pub extern "C" fn wrap(len: usize, width: f32, font: f32, space: f32) -> f32 {
    WORK.with_borrow_mut(|w| {
        let p = &mut w.page;
        p.wrap(len, width, font, space);
        p.pad * 2. + p.pitch * p.lines.len() as f32
    })
}
#[unsafe(no_mangle)]
pub extern "C" fn row(at: usize) -> usize {
    WORK.with_borrow(|w| w.page.row(at))
}
#[unsafe(no_mangle)]
pub extern "C" fn column(at: usize) -> f32 {
    WORK.with_borrow(|w| w.page.x(w.page.row(at), at))
}
#[unsafe(no_mangle)]
pub extern "C" fn vertical(row: usize, x: f32) -> usize {
    WORK.with_borrow(|w| w.page.pick(row.min(w.page.lines.len() - 1), x))
}
#[unsafe(no_mangle)]
pub extern "C" fn pick(x: f32, y: f32, width: f32, height: f32, scroll: f32, z: f32) -> usize {
    WORK.with_borrow_mut(|w| {
        let p = &mut w.page;
        // A second input can arrive after reflow but before the next paint.
        if z == 2. {
            let r = ((y + scroll - p.pad) / p.pitch).floor() as usize;
            return p.pick(r.min(p.lines.len() - 1), x - (width - p.column) * 0.5);
        }
        p.project(width, height, scroll, z);
        let i = p.lines.partition_point(|l| l.mid < y);
        let row = if i == 0 {
            0
        } else if i == p.lines.len() || y - p.lines[i - 1].mid < p.lines[i].mid - y {
            i - 1
        } else {
            i
        };
        let l = &p.lines[row];
        p.pick(row, (x - l.left) / l.scale)
    })
}
#[unsafe(no_mangle)]
pub extern "C" fn draw(
    width: usize,
    height: usize,
    scale: f32,
    scroll: f32,
    z: f32,
    a: usize,
    b: usize,
    caret: usize,
    focus: bool,
) -> *const u32 {
    WORK.with_borrow_mut(|w| {
        w.page
            .project(width as f32 / scale, height as f32 / scale, scroll, z);
        w.page.paint(
            w.kernel.begin(width, height),
            Frame {
                scale,
                z,
                selection: a..b,
                caret,
                focus,
            },
        );
        w.kernel.finish(&w.page.glyphs);
        w.kernel.pixels().as_ptr()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn damage(edge: usize) -> usize {
    WORK.with_borrow(|w| w.kernel.damage().get(edge).copied().unwrap_or_default())
}
#[unsafe(no_mangle)]
pub extern "C" fn invalidate_surface() {
    WORK.with_borrow_mut(|w| w.kernel.invalidate())
}

#[unsafe(no_mangle)]
pub extern "C" fn clear_hits() {
    WORK.with_borrow_mut(|w| {
        for unit in &mut w.page.units {
            unit.found = false;
        }
    })
}
#[unsafe(no_mangle)]
pub extern "C" fn highlight(start: usize, end: usize) {
    WORK.with_borrow_mut(|w| {
        let units = &mut w.page.units;
        let a = units.partition_point(|u| u.at < start);
        for unit in &mut units[a..] {
            if unit.at >= end {
                break;
            }
            unit.found = true;
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(s: &str, width: f32) -> Page {
        let mut p = Page::default();
        p.glyphs.push(Glyph::cut(
            &[255, 255, 0, 255, 255, 255],
            2,
            3.,
            0.,
            1.5,
            1.5,
        ));
        let mut len = 0;
        for ch in s.chars() {
            let glyph = match ch {
                '\n' => BREAK,
                ' ' => SPACE,
                '\t' => TAB,
                _ => 0,
            };
            p.units.push(Unit {
                at: len,
                glyph,
                ..Unit::default()
            });
            len += ch.len_utf16();
        }
        p.wrap(len, width, 20., 5.);
        p
    }

    #[test]
    fn every_caret_survives_wrapping_and_inverse_picking() {
        for text in [
            "",
            "\n",
            "\n\n",
            "   a\n\nb\t\n",
            "abcdefghij",
            "a     foo🚲 text\n",
            "🚲🚲\n ",
            "one two three\n",
        ] {
            for width in [60., 73., 90., 120., 160., 600.] {
                let p = page(text, width);
                for i in 0..=p.units.len() {
                    let at = p.at(i);
                    let row = p.row(at);
                    assert_eq!(p.pick(row, p.x(row, at)), at, "{text:?} at {width}");
                }
            }
        }
    }
    #[test]
    fn last_newline_and_empty_paragraphs_have_addresses() {
        let p = page("ab\n\n🚲\n", 400.);
        assert_eq!(p.lines.len(), 4);
        for (i, at) in [0, 3, 4, 7].into_iter().enumerate() {
            assert_eq!(p.row(at), i);
            assert_eq!(p.pick(i, 0.), at);
        }
    }
    #[test]
    fn wrapped_selection_starts_on_its_own_line() {
        let mut p = page("one two", 80.);
        assert_eq!(p.row(4), 1);
        p.project(80., 150., 0., 2.);
        let mut c = Kernel::default();
        p.paint(
            c.begin(80, 150),
            Frame {
                scale: 1.,
                z: 2.,
                selection: 4..7,
                caret: 7,
                focus: true,
            },
        );
        c.finish(&p.glyphs);
        let first = p.lines[0].mid as usize;
        let second = p.lines[1].mid as usize;
        assert_eq!(c.pixels()[first * 80 + 57], ink::PAPER);
        assert_ne!(c.pixels()[second * 80 + 21], ink::PAPER);
    }
    #[test]
    fn reflow_keeps_the_same_text_address() {
        let s = include_str!("../ferry.txt");
        assert_eq!(s.split_whitespace().count(), 500);
        let mut p = page(s, 1000.);
        let at = s[..s.rfind("hinge").unwrap()].encode_utf16().count();
        let wide = p.row(at);
        p.wrap(p.len, 350., 20., 5.);
        let narrow = p.row(at);
        assert!(narrow > wide);
        for z in [0.0, 0.5, 1.0, 1.6, 2.0] {
            p.project(350., 680., 600., z);
            assert!(p.lines.windows(2).all(|r| r[0].mid <= r[1].mid));
            assert_eq!(p.pick(narrow, p.x(narrow, at)), at);
        }
    }
}
