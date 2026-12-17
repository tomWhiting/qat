// All geometry is in device pixels. The host supplies a typeface once per
// grapheme and a destination for RGBA. It never supplies a finished frame.
use super::{mix, smooth};

pub const PAPER: u32 = 0xff16120e; // #0e1216 in little-endian RGBA
pub type Tone = [f32; 3];
pub const BLUE: Tone = [144., 211., 250.];
pub const TEXT: Tone = [217., 222., 224.];
pub const SLATE: Tone = [103., 130., 150.];
pub fn tint(a: Tone, b: Tone, t: f32) -> Tone {
    std::array::from_fn(|i| mix(a[i], b[i], t))
}

#[derive(Default)]
pub struct Canvas {
    pub width: usize,
    pub accent: Option<(f32, f32, f32)>,
    pub height: usize,
    #[expect(
        clippy::disallowed_types,
        reason = "One reusable RGBA plane for the bounded viewport"
    )]
    pub pixels: Vec<u32>,
    pub(super) clip: [usize; 4],
}

impl Canvas {
    pub fn clear(&mut self, w: usize, h: usize) {
        self.clip = [0, 0, w, h];
        self.width = w;
        self.height = h;
        self.pixels.resize(w * h, PAPER);
        self.pixels.fill(PAPER);
    }
    // Adjacent slices share a pixel by area. Alpha-over would leave a
    // visible seam between two half pixels. Overlap saturates at the ink.
    pub fn rect(&mut self, l: f32, r: f32, t: f32, b: f32, ink: Tone) {
        if r <= l || b <= t {
            return;
        }
        let [x0, y0, right, bottom] = self.clip;
        let x1 = (r.ceil() as usize).min(right);
        let y1 = (b.ceil() as usize).min(bottom);
        for x in (l as usize).max(x0)..x1 {
            let dx = (x as f32 + 1.).min(r) - (x as f32).max(l);
            if dx <= 0. {
                continue;
            }
            // Colour just the ink owned by the selection. Its outline and
            // the clear space between letters are unchanged.
            let ink = if let Some((from, to, t)) = self.accent {
                let overlap = (r.min(x as f32 + 1.).min(to) - l.max(x as f32).max(from)).max(0.);
                tint(ink, [255., 207., 127.], t * overlap / dx)
            } else {
                ink
            };
            for y in (t as usize).max(y0)..y1 {
                let area = dx * ((y as f32 + 1.).min(b) - (y as f32).max(t));
                let p = &mut self.pixels[y * self.width + x];
                let mut color = 0xff000000;
                for (i, c) in ink.into_iter().enumerate() {
                    let shift = 8 * i;
                    let base = ((PAPER >> shift) & 255) as f32;
                    let prev = (*p >> shift) & 255;
                    let channel = (prev as f32 + (c - base) * area + 0.5) as u32;
                    color |= channel.min(c as u32).max(prev) << shift;
                }
                *p = color;
            }
        }
    }

    pub fn bar(&mut self, l: f32, r: f32, y: f32, half: f32, ink: Tone) {
        let radius = half.min((r - l) * 0.5);
        if radius <= 0. {
            return;
        }
        self.rect(l + radius, r - radius, y - half, y + half, ink);
        let n = radius.ceil().max(2.) as usize;
        for i in 0..n {
            let a = i as f32 / n as f32;
            let b = (i + 1) as f32 / n as f32;
            let x = 1. - (a + b) * 0.5;
            let h = half * (1. - x * x).sqrt();
            self.rect(l + radius * a, l + radius * b, y - h, y + h, ink);
            self.rect(r - radius * b, r - radius * a, y - h, y + h, ink);
        }
    }

    // The two ends coincide at the word edge in the reading position.
    // As a word travels, its former neighbours retain their side of the gap.
    pub fn join(&mut self, a: (f32, f32), b: (f32, f32), weight: f32, ink: Tone) {
        let dx = b.0 - a.0;
        if dx.abs() < 0.01 {
            return;
        }
        // Integrate a strip of constant normal width, including on steep turns.
        let n = (dx.abs() * 4.).ceil() as usize;
        let dy = b.1 - a.1;
        for i in 0..n {
            let t = (i as f32 + 0.5) / n as f32;
            let y = a.1 + dy * smooth(t);
            let slope = dy * 6. * t * (1. - t) / dx;
            let h = weight * (1. + slope * slope).sqrt();
            let x = a.0 + dx * t;
            let half = (dx * 0.5 / n as f32).abs();
            self.rect(x - half, x + half, y - h, y + h, ink);
        }
    }
}

// Each vertical run owns a fraction of the closed stroke and a fraction
// of the open glyph. No stroke ordering, timing or per-letter special cases.
struct Slice {
    a: f32,
    b: f32,
    lo: f32,
    hi: f32,
    x: f32,
    top: f32,
    bottom: f32,
}

#[derive(Default)]
pub struct Glyph {
    pub width: f32,
    step: f32,
    pub(super) extent: [f32; 4],
    #[expect(
        clippy::disallowed_types,
        reason = "Cache only occupied runs of one small mask per distinct grapheme"
    )]
    slices: Vec<Slice>,
}

impl Glyph {
    pub fn cut(mask: &[u8], stride: usize, em: f32, origin: f32, middle: f32, width: f32) -> Self {
        if stride == 0 || !mask.len().is_multiple_of(stride) || !em.is_finite() || em <= 0. {
            return Self::default();
        }
        let mut glyph = Self {
            width: width / em,
            extent: [
                -origin / em,
                -middle / em,
                (stride as f32 - origin) / em,
                ((mask.len() / stride) as f32 + 0.15 - middle) / em,
            ],
            step: 1. / em,
            ..Self::default()
        };
        let mut occupied = 0;
        for x in 0..stride {
            let start = glyph.slices.len();
            let mut sum = 0.;
            let mut y = 0;
            let alpha = |y: usize| mask[y * stride + x] as f32 / 255.;
            while y < mask.len() / stride {
                if alpha(y) < 0.12 {
                    y += 1;
                    continue;
                }
                let top = y as f32 + 1. - alpha(y);
                y += 1;
                while y < mask.len() / stride && alpha(y) >= 0.12 {
                    y += 1;
                }
                let bottom = (y as f32 - 1. + alpha(y - 1)).max(top + 0.15);
                let lo = sum;
                sum += bottom - top;
                glyph.slices.push(Slice {
                    a: occupied as f32,
                    b: (occupied + 1) as f32,
                    lo,
                    hi: sum,
                    x: (x as f32 - origin) / em,
                    top: (top - middle) / em,
                    bottom: (bottom - middle) / em,
                });
            }
            if sum > 0. {
                occupied += 1;
                for run in &mut glyph.slices[start..] {
                    run.lo = run.lo * 2. / sum - 1.;
                    run.hi = run.hi * 2. / sum - 1.;
                }
            }
        }
        for run in &mut glyph.slices {
            run.a /= occupied as f32;
            run.b /= occupied as f32;
        }
        glyph
    }

    // Position relative to the side bearing. A connection starts on an
    // occupied slice, even if the letter has a wide margin or a descender.
    pub fn seam(&self, right: bool) -> Option<(f32, f32)> {
        let run = if right {
            self.slices.last()?
        } else {
            self.slices.first()?
        };
        let x = run.x + self.step * 0.5 - if right { self.width } else { 0. };
        Some((x, (run.top + run.bottom) * 0.5))
    }

    pub fn project(&self, canvas: &mut Canvas, cell: Cell) {
        let Cell {
            left,
            right,
            x,
            y,
            size,
            half,
            lift,
            share,
            ink,
        } = cell;
        if self.slices.is_empty() {
            return;
        }
        if lift == 0. {
            canvas.rect(left, right, y - half, y + half, ink);
            return;
        }
        for s in &self.slices {
            let a = mix(mix(left, right, s.a), x + s.x * size, lift);
            let b = mix(mix(left, right, s.b), x + (s.x + self.step) * size, lift);
            let t = y + mix(s.lo * half, share.project(s.top) * size, lift);
            let u = y + mix(s.hi * half, share.project(s.bottom) * size, lift);
            canvas.rect(a, b, t, u, ink);
        }
    }
}

// At the source the occurrences tile one glyph from top to bottom.
// The neighbours of every seam converge to precisely the same coordinate.
// Until then, compress only the part outside each occurrence's share.
#[derive(Default, Clone, Copy, PartialEq)]
pub struct Share {
    pub index: f32,
    pub count: f32,
    pub fold: f32,
}
impl Share {
    pub fn project(self, y: f32) -> f32 {
        if self.fold == 0. || self.count <= 1. {
            return y;
        }
        let cut = |i: f32| {
            if i == 0. {
                -2.
            } else if i == self.count {
                2.
            } else {
                0.84 * (i / self.count - 0.5)
            }
        };
        let (lo, hi) = (cut(self.index), cut(self.index + 1.));
        if lo > hi {
            return y;
        }
        mix(y, y.max(lo).min(hi), self.fold)
    }
}

#[derive(Clone, Copy, PartialEq)]
pub struct Cell {
    pub left: f32,
    pub right: f32,
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub half: f32,
    pub lift: f32,
    pub share: Share,
    pub ink: Tone,
}
