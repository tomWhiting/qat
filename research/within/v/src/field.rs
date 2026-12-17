use crate::ink::{BLUE, Canvas, Cell, Glyph, SLATE, Share, TEXT, tint};
use crate::{mix, step};

#[derive(Default)]
#[expect(
    clippy::disallowed_types,
    reason = "Bounded active piece, rebuilt on an edit and reused at every distance"
)]
pub struct Field {
    pub glyphs: Vec<Glyph>,
    pub places: Vec<Place>,
    pub rows: Vec<Row>,
    pub selection: std::ops::Range<usize>,
}

#[derive(Default)]
pub struct Place {
    pub row: usize,
    pub source: usize,
    pub start: f32,
    pub width: f32,
    #[expect(
        clippy::disallowed_types,
        reason = "Atlas references only, one per grapheme in the place"
    )]
    pub letters: Vec<usize>,
    pub pos: Position,
}

#[derive(Default, Clone, Copy)]
pub struct Position {
    pub left: f32,
    pub y: f32,
    pub size: f32,
    pub open: f32,
    pub share: Share,
}

#[derive(Default)]
pub struct Row {
    pub first: usize,
    pub end: usize,
    pub width: f32,
    pub group: usize,
    pub inspect: f32,
    anchor: Option<usize>,
    y: f32,
    left: f32,
    size: f32,
    half: f32,
    read: f32,
}

pub struct View {
    pub w: f32,
    pub h: f32,
    pub scale: f32,
    pub z: f32,
    pub held: usize,
}

impl Field {
    pub fn clear(&mut self) {
        self.places.clear();
        self.rows.clear();
    }
    pub fn add(&mut self, row: usize, group: usize, source: usize, gap: f32) {
        let i = self.places.len();
        if row == self.rows.len() {
            self.rows.push(Row {
                first: i,
                group,
                ..Row::default()
            });
        }
        let line = &mut self.rows[row];
        line.end = i + 1;
        line.width += gap;
        self.places.push(Place {
            row,
            source,
            start: line.width,
            ..Place::default()
        });
    }
    pub fn letter(&mut self, glyph: usize) {
        let p = self.places.last_mut().unwrap();
        p.letters.push(glyph);
        let width = self.glyphs[glyph].width;
        p.width += width;
        self.rows[p.row].width += width;
    }

    // The row, the word in the row and its individual letters are all
    // partitions of the same horizontal interval. Source identity, never
    // string equality, determines which intervals can meet.
    pub fn layout(&mut self, v: &View) {
        let &View {
            w,
            h,
            scale,
            z,
            held,
        } = v;
        let chosen = &self.places[held];
        let source = chosen.source;
        let count = self.rows.len();
        let max_width = self.rows.iter().map(|r| r.width).fold(1., f32::max);
        let groups = self.rows[count - 1].group as f32;
        let extent = (count - 1) as f32 + groups * 0.46;
        let pitch = (h * 0.85 / (extent + 1.)).min(48. * scale);
        let base = (pitch * 0.62).min(w * 0.86 / max_width).min(30. * scale);
        let mut before: f32 = 0.;
        let mut after: f32 = 0.;
        let mut center = 0.;
        let mut n = 0.;
        for (i, row) in self.rows.iter_mut().enumerate() {
            row.anchor = (row.first..row.end).find(|&j| self.places[j].source == source);
            row.y = h * 0.5 + pitch * (i as f32 + row.group as f32 * 0.46 - extent * 0.5);
            if let Some(j) = row.anchor {
                let p = &self.places[j];
                before = before.max(p.start);
                after = after.max(row.width - p.start - p.width);
                center += row.y;
                n += 1.;
            }
        }
        center /= n;
        let a = step(z, 0., 0.52);
        let b = step(z, 0.25, 1.);
        let read = step(z, 1., 2.);
        let apart = step(z, 2., 2.65);
        let gather = step(z, 2.22, 3.);
        let frame = step(z, 2., 3.);
        let branches = if n > 1. { 2.95 } else { 0.24 };
        let magnify = if n > 1. { 1.32 } else { 1.2 };
        let size = (w * 0.88 / (before + after + 2. * branches + chosen.width * magnify))
            .min(pitch * 0.64);
        let goal = (w + (before - after) * size) * 0.5;
        let source_width = chosen.width * size * magnify;
        let left = (w - base * max_width) * 0.5;
        // The blank lane outside the joins can hold a second reading.
        // Preserve the source and every line's vertical address.
        let left_bank = goal - source_width * 0.5 - branches * size;
        let right_bank = w - goal - source_width * 0.5 - branches * size;
        let from_right = n > 1. && after > before * 1.8;
        let room = if n <= 1. {
            w * 0.88
        } else if from_right {
            right_bank - w * 0.075
        } else {
            left_bank - w * 0.075
        };
        let mut index = 0.;
        for row in &mut self.rows {
            let group = h * 0.5
                + (row.group as f32 - groups * 0.5) * (pitch * 1.7).min(h * 0.7 / (groups + 1.));
            let closed = h * 0.5 + (group - h * 0.5) * a + (row.y - group) * b;
            let bar = (row.width * base).min(w * 0.86);
            let span = mix(scale * 13., bar, step(z, 0.06, 1.));
            row.left = mix(w * 0.5, left + bar * 0.5, b) - span * 0.5;
            row.y = closed;
            row.size = span / row.width.max(0.001);
            row.read = read;
            row.half = mix(6.5 * scale, 1.35 * scale, step(z, 0., 0.87));
            if row.anchor.is_none() {
                // Unrelated rows retain their vertical address, even at the
                // source. They can still be picked to return to their place.
                let fold = step(z, 2., 2.67);
                row.read *= 1. - fold * (1. - row.inspect);
                let small = (0.114 * w / max_width).min(6. * scale);
                let full = (room.max(w * 0.06) / row.width).min(pitch * 0.47);
                let size = mix(small, full, step(row.inspect, 0., 0.68));
                row.size = mix(row.size, size, frame);
                let edge = if from_right {
                    w * 0.947 - size * row.width
                } else {
                    w * 0.053
                };
                row.left = mix(row.left, edge, frame);
                row.half = mix(row.half, 0.83 * scale, frame);
            }
            for j in row.first..row.end {
                let p = &self.places[j];
                let mut pos = Position {
                    left: row.left + p.start * row.size,
                    y: row.y,
                    size: row.size,
                    open: row.read,
                    share: Share::default(),
                };
                if let Some(k) = row.anchor {
                    let offset = if j < k {
                        -1.
                    } else if j > k {
                        1.
                    } else {
                        0.
                    };
                    let (x, s) = if j == k {
                        (goal - source_width * 0.5, size * magnify)
                    } else {
                        let target = goal + offset * (source_width * 0.5 + branches * size);
                        let local = p.start - self.places[k].start;
                        (
                            target
                                + (if j < k {
                                    local
                                } else {
                                    local - self.places[k].width
                                }) * size,
                            size,
                        )
                    };
                    pos.left = mix(pos.left, x, apart);
                    pos.size = mix(pos.size, s, apart);
                    if j == k {
                        pos.y = mix(row.y, center, gather);
                        pos.share = Share {
                            index,
                            count: n,
                            fold: gather,
                        };
                        index += 1.;
                    }
                }
                self.places[j].pos = pos;
            }
        }
    }

    pub fn paint(&self, c: &mut Canvas, v: &View) {
        let selected = &self.places[v.held];
        let converge = step(v.z, 2., 3.);
        let first = step(v.z, 0.12, 0.92);
        for row in &self.rows {
            c.accent = row.anchor.and_then(|k| {
                let range = &self.selection;
                let partial = !range.is_empty() && range.len() < selected.letters.len();
                partial.then(|| {
                    (
                        self.edge(k, range.start),
                        self.edge(k, range.end),
                        step(v.z, 0.42, 0.95),
                    )
                })
            });
            let tone = tint(BLUE, if row.anchor.is_some() { BLUE } else { SLATE }, first);
            if row.read == 0. {
                c.bar(
                    row.left,
                    row.left + row.width * row.size,
                    row.y,
                    row.half,
                    tone,
                );
                continue;
            }
            if let Some(k) = row.anchor {
                let p = &self.places[k];
                let pos = p.pos;
                if converge > 0. && pos.share.count > 1. {
                    for sign in [-1., 1.] {
                        if (sign < 0. && k == row.first) || (sign > 0. && k + 1 == row.end) {
                            continue;
                        }
                        let tip = pos.left + if sign < 0. { 0. } else { p.width * pos.size };
                        let edge = if sign < 0. {
                            let q = &self.places[k - 1];
                            q.pos.left + q.pos.size * q.width
                        } else {
                            self.places[k + 1].pos.left
                        };
                        let pull = step(v.z, 2., 2.65);
                        let id = if sign > 0. {
                            p.letters.last()
                        } else {
                            p.letters.first()
                        };
                        let Some((x, y)) = id.and_then(|&id| self.glyphs[id].seam(sign > 0.))
                        else {
                            continue;
                        };
                        let start = tip + mix(x, sign * 0.20, pull) * pos.size;
                        let room = ((edge - start) * sign - 0.24 * pos.size * pull).max(0.);
                        let end = start + sign * room * pull;
                        let rise = y * pos.size * (1. - pull);
                        c.join(
                            (end, row.y + rise),
                            (start, pos.y + rise),
                            v.scale * 0.59,
                            tint(SLATE, BLUE, 0.42),
                        );
                    }
                }
            }
            for j in row.first..row.end {
                let p = &self.places[j];
                let pos = p.pos;
                let words = step(pos.open, 0., 0.31);
                let letters = step(pos.open, 0.25, 0.6);
                let lift = step(pos.open, 0.52, 1.);
                let ink = if p.source == selected.source {
                    if j == v.held {
                        BLUE
                    } else {
                        tint(BLUE, [97., 172., 212.], words * (1. - converge))
                    }
                } else {
                    tint(tone, TEXT, step(pos.open, 0.34, 1.))
                };
                let right = pos.left + p.width * pos.size;
                let prev = if j == row.first {
                    pos.left
                } else {
                    let q = &self.places[j - 1];
                    q.pos.left + q.width * q.pos.size
                };
                let next = if j + 1 == row.end {
                    right
                } else {
                    self.places[j + 1].pos.left
                };
                let l = mix(
                    if j == row.first {
                        row.left
                    } else {
                        (prev + pos.left) * 0.5
                    },
                    pos.left,
                    words,
                );
                let r = mix((right + next) * 0.5, right, words);
                if letters == 0. {
                    c.rect(l, r, pos.y - row.half, pos.y + row.half, ink);
                    continue;
                }
                let mut x = pos.left;
                for &id in &p.letters {
                    let g = &self.glyphs[id];
                    let w = g.width * pos.size;
                    let inset = w.min(pos.size * 0.65) * 0.135 * letters;
                    g.project(
                        c,
                        Cell {
                            left: x + inset,
                            right: x + w - inset,
                            x,
                            y: pos.y,
                            size: pos.size,
                            half: row.half,
                            lift,
                            share: pos.share,
                            ink,
                        },
                    );
                    x += w;
                }
            }
        }
    }

    pub fn pick(&self, x: f32, y: f32) -> usize {
        let mut best = f32::INFINITY;
        let mut id = 0;
        for (i, p) in self.places.iter().enumerate() {
            let pos = p.pos;
            let dx = x - x.clamp(pos.left, pos.left + p.width * pos.size);
            let d = (y - pos.y).abs() * 1.6 + dx.abs();
            if d < best {
                best = d;
                id = i;
            }
        }
        id
    }

    pub fn edge(&self, i: usize, at: usize) -> f32 {
        let p = &self.places[i];
        p.pos.left
            + p.letters
                .iter()
                .take(at)
                .map(|&j| self.glyphs[j].width)
                .sum::<f32>()
                * p.pos.size
    }
}
