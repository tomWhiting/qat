//! Device-space ink. The caller supplies source identity, layout and time.
//! Two reusable command lists, one plane. No document or windowing model.
pub mod ink;
use ink::{Canvas, Cell, Glyph, PAPER, Tone};

pub fn mix(a: f32, b: f32, t: f32) -> f32 {
    a * (1. - t) + b * t
}
pub fn smooth(t: f32) -> f32 {
    t * t * (3. - 2. * t)
}

pub type Point = [f32; 2];
type Bounds = [f32; 4];

#[derive(Clone, Copy, PartialEq)]
pub enum Shape {
    Rect(Point, Point),
    // A circle is a bar with width equal to height.
    Bar {
        left: f32,
        right: f32,
        y: f32,
        half: f32,
    },
    Triangle([Point; 3]),
    Line(Point, Point, f32),
    Glyph(u32, Cell),
}

impl Shape {
    fn bounds(self, atlas: &[Glyph]) -> Bounds {
        match self {
            Self::Rect([l, t], [r, b]) => [l, t, r, b],
            Self::Bar {
                left,
                right,
                y,
                half,
            } => [left, y - half, right, y + half],
            Self::Triangle([[x, y], [u, v], [a, b]]) => [
                x.min(u).min(a),
                y.min(v).min(b),
                x.max(u).max(a),
                y.max(v).max(b),
            ],
            Self::Line([x, y], [u, v], radius) => [
                x.min(u) - radius,
                y.min(v) - radius,
                x.max(u) + radius,
                y.max(v) + radius,
            ],
            Self::Glyph(id, c) => {
                // Enclose the closed stroke and the whole open mask, including
                // negative bearings. Every intermediate slice lies between them.
                let [l, t, r, b] = atlas[id as usize].extent;
                [
                    c.left.min(c.x + l * c.size),
                    c.y - c.half.max(-c.share.project(t) * c.size),
                    c.right.max(c.x + r * c.size),
                    c.y + c.half.max(c.share.project(b) * c.size),
                ]
            }
        }
    }

    fn draw(self, canvas: &mut Canvas, atlas: &[Glyph], ink: Tone) {
        match self {
            Self::Rect([l, t], [r, b]) => canvas.rect(l, r, t, b, ink),
            Self::Bar {
                left,
                right,
                y,
                half,
            } => canvas.bar(left, right, y, half, ink),
            Self::Glyph(id, c) => atlas[id as usize].project(canvas, Cell { ink, ..c }),
            Self::Triangle(p) => polygon(canvas, &p, ink),
            Self::Line([x, y], [u, v], radius) => {
                let (dx, dy) = (u - x, v - y);
                let len = (dx * dx + dy * dy).sqrt();
                if len > 0. && radius > 0. {
                    let (a, b) = (-dy * radius / len, dx * radius / len);
                    polygon(
                        canvas,
                        &[
                            [x + a, y + b],
                            [u + a, v + b],
                            [u - a, v - b],
                            [x - a, y - b],
                        ],
                        ink,
                    )
                }
            }
        }
    }
}

// Clip work to visible rows. Four horizontal samples integrate a convex
// shape through the same fractional rectangle operation as type.
fn polygon(canvas: &mut Canvas, points: &[Point], ink: Tone) {
    let [_, top, _, bottom] = canvas.clip;
    let lo = points.iter().map(|p| p[1] as usize).min().unwrap().max(top);
    let hi = points
        .iter()
        .map(|p| p[1].ceil() as usize)
        .max()
        .unwrap()
        .min(bottom);
    for row in lo..hi {
        for part in 0..4 {
            let t = row as f32 + part as f32 * 0.25;
            let y = t + 0.125;
            let (mut l, mut r) = (f32::INFINITY, f32::NEG_INFINITY);
            let [mut u, mut v] = *points.last().unwrap();
            for &[x, h] in points {
                if (h <= y) != (v <= y) {
                    let cut = mix(x, u, (y - h) / (v - h));
                    l = l.min(cut);
                    r = r.max(cut);
                }
                (u, v) = (x, h);
            }
            canvas.rect(l, r, t, t + 0.25, ink);
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Mark {
    shape: Shape,
    ink: Tone,
    accent: Option<(f32, f32, f32)>,
}

#[derive(Default)]
#[expect(
    clippy::disallowed_types,
    reason = "Reuse the bounded visible commands across frames"
)]
pub struct Scene {
    pub width: usize,
    pub height: usize,
    pub accent: Option<(f32, f32, f32)>,
    marks: Vec<Mark>,
}

impl Scene {
    pub fn push(&mut self, shape: Shape, ink: Tone) {
        self.marks.push(Mark {
            shape,
            ink,
            accent: self.accent,
        });
    }
    pub fn rect(&mut self, l: f32, r: f32, t: f32, b: f32, ink: Tone) {
        self.push(Shape::Rect([l, t], [r, b]), ink);
    }
    pub fn bar(&mut self, l: f32, r: f32, y: f32, half: f32, ink: Tone) {
        self.push(
            Shape::Bar {
                left: l,
                right: r,
                y,
                half,
            },
            ink,
        );
    }
    pub fn circle(&mut self, [x, y]: Point, radius: f32, ink: Tone) {
        self.bar(x - radius, x + radius, y, radius, ink);
    }
    pub fn glyph(&mut self, id: u32, cell: Cell) {
        self.push(Shape::Glyph(id, cell), cell.ink);
    }
}

#[derive(Default)]
pub struct Kernel {
    front: Scene,
    back: Scene,
    canvas: Canvas,
    stale: bool,
}

impl Kernel {
    pub fn begin(&mut self, width: usize, height: usize) -> &mut Scene {
        self.back.width = width;
        self.back.height = height;
        self.back.accent = None;
        self.back.marks.clear();
        &mut self.back
    }
    /// Call before replacing atlas entries or after losing the destination.
    pub fn invalidate(&mut self) {
        self.stale = true;
    }
    pub fn pixels(&self) -> &[u32] {
        &self.canvas.pixels
    }
    /// Half-open dirty bounds in device pixels. Empty means no transfer.
    pub fn damage(&self) -> [usize; 4] {
        self.canvas.clip
    }
    pub fn finish(&mut self, atlas: &[Glyph]) {
        let w = self.back.width;
        let h = self.back.height;
        let c = &mut self.canvas;
        let full = self.stale || w != c.width || h != c.height;
        if full {
            c.clear(w, h);
            self.stale = false;
        } else {
            let mut area = [w, h, 0, 0];
            let mut grow = |m: &Mark| {
                let [l, t, r, b] = m.shape.bounds(atlas);
                // One sample of slack for fractional interpolation.
                area[0] = area[0].min((l - 1.) as usize);
                area[1] = area[1].min((t - 1.) as usize);
                area[2] = area[2].max(((r + 1.).ceil() as usize).min(w));
                area[3] = area[3].max(((b + 1.).ceil() as usize).min(h));
            };
            let (mut a, mut b) = (self.front.marks.as_slice(), self.back.marks.as_slice());
            let common = a.iter().zip(b).take_while(|(x, y)| x == y).count();
            a = &a[common..];
            b = &b[common..];
            // Align the remaining tails after insertion or deletion. Any
            // pairing is safe if both sides of every mismatch contribute.
            if a.len() < b.len() {
                std::mem::swap(&mut a, &mut b);
            }
            let (extra, rest) = a.split_at(a.len() - b.len());
            for m in extra {
                grow(m);
            }
            for (x, y) in rest.iter().zip(b) {
                if x != y {
                    grow(x);
                    grow(y);
                }
            }
            let [l, t, r, b] = area;
            if r <= l || b <= t {
                c.clip = [0; 4];
                std::mem::swap(&mut self.front, &mut self.back);
                return;
            }
            c.clip = area;
            for row in t..b {
                c.pixels[row * w + l..row * w + r].fill(PAPER);
            }
        }
        let [l, t, r, b] = c.clip;
        for m in &self.back.marks {
            if !full {
                let [x, y, u, v] = m.shape.bounds(atlas);
                if x > r as f32 + 1. || y > b as f32 + 1. || u < l as f32 - 1. || v < t as f32 - 1.
                {
                    continue;
                }
            }
            c.accent = m.accent;
            m.shape.draw(c, atlas, m.ink);
        }
        std::mem::swap(&mut self.front, &mut self.back);
    }
}
