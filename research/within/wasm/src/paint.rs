use crate::sheet::{HEIGHT, PAD, Sheet, View};

// Flat ABI. The browser blits rectangles and shaped text runs in one batch.
// No calls back into the host for individual glyphs or lines.
pub type Mark = [f32; 7];
const TYPE: f32 = 0.0;
const BARS: f32 = 1.0;
const MATCH: f32 = 2.0;
const SELECT: f32 = 3.0;
const CURRENT: f32 = 4.0;

pub struct Screen {
    pub width: f32,
    pub height: f32,
    pub left: f32,
    pub cell: f32,
    pub selection: (usize, usize),
}

fn gap(unit: u16) -> bool {
    matches!(unit, 9 | 13 | 32)
}
pub fn advance(col: usize, unit: u16) -> usize {
    match unit {
        9 => (col / 4 + 1) * 4,
        0xDC00..=0xDFFF => col,
        _ => col + 1,
    }
}

impl Screen {
    #[expect(
        clippy::disallowed_types,
        reason = "Reuse the caller's frame storage across viewport changes"
    )]
    pub fn paint(&self, doc: &Sheet, view: View, out: &mut Vec<Mark>) {
        out.clear();
        let count = doc.starts.len();
        let x0 = PAD - self.left;
        let mut i = view.hit(0.0, count);
        let mut found = doc.matches.partition_point(|&m| m < doc.starts[i]);
        while i < count {
            let y = view.y(i);
            if y >= self.height {
                break;
            }
            // Subpixel lines occupy one band. Never cross the current line.
            let next = if view.y(i + 1) - y < 1.0 {
                let limit = if i < view.held { view.held } else { count };
                view.hit(y + 1.0, count).max(i + 1).min(limit)
            } else {
                i + 1
            };
            let h = (view.y(next) - y).max(0.5);
            let mid = y + h * 0.5;
            let start = doc.starts[i];
            let end = doc.end(next - 1);
            if i == view.held {
                out.push([CURRENT, 0., 0., 0., y, self.width, HEIGHT]);
            }
            let first_hit = found;
            found += doc.matches[found..].partition_point(|&m| m < end);
            if h < 1.0 || next > i + 1 {
                // Envelope of the covered lines. Do not fetch their contents.
                let extent = (i..next)
                    .map(|j| doc.end(j) - doc.starts[j])
                    .max()
                    .unwrap_or(0);
                let w = (extent as f32 * self.cell - self.left).min(self.width - 2. * PAD);
                if w > 0. {
                    out.push([BARS, 0., 0., PAD, y, w, h.max(1.) * 0.68]);
                }
                if first_hit < found {
                    out.push([MATCH, 0., 0., 1., y - 1., 9., 3.]);
                }
                i = next;
                continue;
            }
            let end = doc.end(i);
            if first_hit < found || (self.selection.0 < end && self.selection.1 > start) {
                let mut cursor = start;
                let mut col = 0;
                let mut xpos = |at: usize| {
                    while cursor < at {
                        col = advance(col, doc.text[cursor]);
                        cursor += 1;
                    }
                    x0 + col as f32 * self.cell
                };
                for &m in &doc.matches[first_hit..found] {
                    let x = xpos(m);
                    if x >= self.width {
                        break;
                    }
                    let w = xpos((m + doc.query.len()).min(end)) - x;
                    if x + w <= 0. {
                        continue;
                    }
                    out.push([MATCH, 0., 0., x, mid - h.max(4.) / 2., w, h.max(4.)]);
                }
                if self.selection.0 < end
                    && self.selection.1 > start
                    && self.selection.0 != self.selection.1
                {
                    let col_at =
                        |at: usize| doc.text[start..at].iter().copied().fold(0, advance) as f32;
                    let x = x0 + col_at(self.selection.0.max(start)) * self.cell;
                    let w = x0 + col_at(self.selection.1.min(end)) * self.cell - x;
                    out.push([SELECT, 0., 0., x, y, w, h]);
                }
            }
            // The same baseline through every scale. Word strokes meet the
            // type as it flattens. Only whitespace sets their boundaries.
            let flat = ((8. - h) / 4.).clamp(0., 1.);
            if flat > 0. {
                let mut col = 0;
                let mut run = None;
                for c in doc.text[start..end].iter().copied().chain([32]) {
                    let x = x0 + col as f32 * self.cell;
                    if gap(c) || x >= self.width {
                        if let Some(from) = run.take() {
                            let thickness = flat * (h * 0.46).min(2.);
                            if x > 0. {
                                out.push([
                                    BARS,
                                    0.,
                                    0.,
                                    from,
                                    mid - thickness / 2.,
                                    x - from,
                                    thickness,
                                ]);
                            }
                        }
                        if x >= self.width {
                            break;
                        }
                    } else if run.is_none() {
                        run = Some(x);
                    }
                    col = advance(col, c);
                }
            }
            if flat < 1. {
                // Split at tabs so the browser and the index use identical stops.
                let mut col = 0;
                let mut from = start;
                while from < end {
                    let x = x0 + col as f32 * self.cell;
                    if x >= self.width {
                        break;
                    }
                    let c = doc.text[from];
                    if c == 9 || x < -self.cell * 2. {
                        col = advance(col, c);
                        from += 1;
                        continue;
                    }
                    let mut to = from;
                    while to < end && doc.text[to] != 9 {
                        let unit = doc.text[to];
                        if x0 + col as f32 * self.cell >= self.width
                            && !(0xdc00..=0xdfff).contains(&unit)
                        {
                            break;
                        }
                        col = advance(col, unit);
                        to += 1;
                    }
                    out.push([
                        TYPE,
                        from as f32,
                        to as f32,
                        x,
                        mid,
                        1.,
                        h / HEIGHT * (1. - flat),
                    ]);
                    from = to;
                }
            }
            i = next;
        }
    }
}
