#![expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "Shared curves and source chains avoid copying split parents. Path depth, expanded nodes, IDs and vertex counts are capped."
)]
//! One path. Camera zoom is an input to measurement, never to storage.
use std::{
    f64::consts::{PI, TAU},
    rc::Rc,
};
mod sample;
pub use sample::{Node, Transform, sample_between};
mod saved;
#[cfg(all(target_arch = "wasm32", feature = "score-bridge"))]
mod web;
pub type Result<T> = std::result::Result<T, String>;
pub type Point = [f64; 2];
pub type Strips = Vec<Vec<Point>>;
const LIMIT: usize = 65536;
fn require(ok: bool, field: &str, value: impl std::fmt::Display) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(format!("{field} = {value} outside supported range"))
    }
}
fn finite(x: f64) -> bool {
    x.is_finite() && x.abs() <= 1e140
}
fn valid(p: Point) -> bool {
    p.into_iter().all(finite)
}
fn unit(name: &str, x: f64) -> Result<()> {
    require((0.0..=1.0).contains(&x), name, x)
}
fn add(a: Point, b: Point, k: f64) -> Point {
    [a[0] + k * b[0], a[1] + k * b[1]]
}
fn sub(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1]]
}
fn mix(a: Point, b: Point, t: f64) -> Point {
    add(a, sub(b, a), t)
}
fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}
fn norm([x, y]: Point) -> f64 {
    x.hypot(y)
}
fn dir(a: f64) -> Point {
    [a.cos(), a.sin()]
}
fn sinc(a: f64) -> f64 {
    if a == 0.0 { 1.0 } else { a.sin() / a }
}
fn nearest(a: f64) -> f64 {
    a - TAU * (a / TAU + 0.5).floor()
}
#[derive(Clone, Debug, PartialEq)]
pub enum Id {
    Number(i64),
    Text(String),
}
impl Id {
    fn check(&self) -> Result<()> {
        match self {
            Self::Number(n) => require(n.unsigned_abs() < 1 << 53, "path.id", n),
            Self::Text(s) => require(s.len() <= 4096, "path.id.bytes", s.len()),
        }
    }
    fn prefix(&self) -> String {
        match self {
            Self::Number(n) => format!("number:{n}"),
            Self::Text(s) => format!("string:{s}"),
        }
    }
}
#[derive(Debug, Clone, PartialEq)]
pub struct Style {
    pub stroke: Option<String>,
    pub width: f64,
    pub fill: Option<String>,
    pub opacity: f64,
    pub cap: String,
    pub join: String,
    pub scale_stroke: bool,
    pub dash: Vec<f64>,
    pub offset: f64,
    pub rule: String,
    pub miter_limit: f64,
}
impl Default for Style {
    fn default() -> Self {
        Self {
            stroke: Some("currentColor".into()),
            width: 1.,
            fill: None,
            opacity: 1.,
            cap: "round".into(),
            join: "round".into(),
            scale_stroke: false,
            dash: vec![],
            offset: 0.,
            rule: "nonzero".into(),
            miter_limit: 10.,
        }
    }
}
impl Style {
    fn check(&self) -> Result<()> {
        unit("ink.opacity", self.opacity)?;
        require(
            finite(self.width) && self.width >= 0.,
            "ink.width",
            self.width,
        )?;
        require(
            finite(self.miter_limit) && self.miter_limit > 0.,
            "ink.miterLimit",
            self.miter_limit,
        )?;
        require(finite(self.offset), "ink.offset", self.offset)?;
        require(
            self.dash.len() <= LIMIT && self.dash.iter().all(|&x| finite(x) && x >= 0.),
            "ink.dash length or entry",
            self.dash.len(),
        )?;
        require(
            matches!(self.cap.as_str(), "round" | "square" | "butt"),
            "ink.cap",
            &self.cap,
        )?;
        require(
            matches!(self.join.as_str(), "round" | "miter" | "bevel"),
            "ink.join",
            &self.join,
        )?;
        require(
            matches!(self.rule.as_str(), "evenodd" | "nonzero"),
            "ink.rule",
            &self.rule,
        )?;
        for s in [&self.fill, &self.stroke].into_iter().flatten() {
            require(s.len() <= 4096, "ink.colour.bytes", s.len())?
        }
        Ok(())
    }
    fn blend(&self, b: &Self, t: f64) -> Result<Self> {
        if self == b {
            return Ok(self.clone());
        }
        let mut s = if t < 0.5 { self } else { b }.clone();
        s.width = lerp(self.width, b.width, t);
        s.opacity = lerp(self.opacity, b.opacity, t);
        s.miter_limit = lerp(self.miter_limit, b.miter_limit, t);
        s.offset = lerp(self.offset, b.offset, t);
        s.dash = (0..self.dash.len().max(b.dash.len()))
            .map(|i| {
                lerp(
                    *self.dash.get(i).unwrap_or(&0.),
                    *b.dash.get(i).unwrap_or(&0.),
                    t,
                )
            })
            .collect();
        let colour = |a: &Option<String>, b: &Option<String>| {
            if a == b {
                return a.clone();
            }
            let x = a.as_deref().unwrap_or("transparent");
            let y = b.as_deref().unwrap_or("transparent");
            let rgb = |c: &str| {
                c.strip_prefix('#')
                    .filter(|s| s.len() == 6 && s.bytes().all(|d| d.is_ascii_hexdigit()))
                    .and_then(|s| u32::from_str_radix(s, 16).ok())
            };
            if let (Some(u), Some(v)) = (rgb(x), rgb(y)) {
                let mut out = String::from("#");
                for shift in [16, 8, 0] {
                    out.push_str(&format!(
                        "{:02x}",
                        lerp(
                            ((u >> shift) & 255u32) as f64,
                            ((v >> shift) & 255u32) as f64,
                            t
                        )
                        .round() as u8
                    ));
                }
                Some(out)
            } else {
                Some(format!("color-mix(in srgb, {x} {}%, {y})", 100. * (1. - t)))
            }
        };
        s.stroke = colour(&self.stroke, &b.stroke);
        s.fill = colour(&self.fill, &b.fill);
        s.check()?;
        Ok(s)
    }
}
#[derive(Debug, Clone, PartialEq)]
struct Origin {
    id: Id,
    range: Point,
    parent: Option<Rc<Origin>>,
}
#[derive(Debug, Clone, Copy, PartialEq)]
struct Run {
    mid: Point,
    heading: f64,
    turn: f64,
    length: f64,
}
impl Run {
    fn at(self, t: f64) -> Point {
        let d = t - 0.5;
        let half = d * self.turn / 2.;
        add(
            self.mid,
            dir(self.heading + half),
            self.length * d * sinc(half),
        )
    }
    fn centre(self) -> Point {
        if self.turn == 0. {
            self.mid
        } else {
            add(
                self.mid,
                dir(self.heading + PI / 2.),
                self.length * ((1. - sinc(self.turn / 2.)) / self.turn),
            )
        }
    }
    fn bend(self, b: Self, t: f64) -> Self {
        let (heading, turn) = if self.length == 0. {
            (b.heading, b.turn)
        } else if b.length == 0. {
            (self.heading, self.turn)
        } else {
            (
                self.heading + nearest(b.heading - self.heading) * t,
                lerp(self.turn, b.turn, t),
            )
        };
        let mut r = Self {
            mid: [0., 0.],
            heading,
            turn,
            length: lerp(self.length, b.length, t),
        };
        r.mid = sub(mix(self.centre(), b.centre(), t), r.centre());
        r
    }
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    Bend,
    Straight,
}
type Link = Rc<Curve>;
#[derive(Debug, PartialEq)]
enum Curve {
    Run(Run),
    Oval(Point, Point, f64, f64),
    Knots(Vec<Point>, bool),
    Slice(Link, Point),
    Many(Vec<Link>, bool),
    Blend(Link, Link, f64, Mode),
}
impl Curve {
    fn run(&self) -> Option<Run> {
        match self {
            Self::Run(r) => Some(*r),
            Self::Slice(c, [a, b]) => {
                let r = c.run()?;
                let t = (a + b) / 2.;
                Some(Run {
                    mid: r.at(t),
                    heading: r.heading + (t - 0.5) * r.turn,
                    turn: r.turn * (b - a),
                    length: r.length * (b - a),
                })
            }
            _ => None,
        }
    }
    // Count expanded references too, so shared DAGs cannot cause an
    // exponential traversal when saved or measured.
    fn budget(&self, depth: u32, left: &mut usize) -> Result<()> {
        require(depth < 64, "path.depth", depth)?;
        let cost = match self {
            Self::Knots(v, _) => v.len(),
            _ => 1,
        };
        *left = left.checked_sub(cost).ok_or("path.nodes exceeds 131072")?;
        match self {
            Self::Slice(c, _) => c.budget(depth + 1, left)?,
            Self::Many(v, _) => {
                for c in v {
                    c.budget(depth + 1, left)?
                }
            }
            Self::Blend(a, b, ..) => {
                a.budget(depth + 1, left)?;
                b.budget(depth + 1, left)?
            }
            _ => {}
        }
        Ok(())
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct Path {
    curve: Link,
    id: Id,
    style: Rc<Style>,
    source: Option<Rc<Origin>>,
}
impl Path {
    fn new(curve: Curve) -> Result<Self> {
        curve.budget(0, &mut 131072)?;
        let id = saved::fingerprint(&curve)?;
        Ok(Self {
            curve: Rc::new(curve),
            id,
            style: Rc::default(),
            source: None,
        })
    }
    fn with(&self, c: Curve) -> Result<Self> {
        c.budget(0, &mut 131072)?;
        Ok(Self {
            curve: Rc::new(c),
            ..self.clone()
        })
    }
    pub fn id(&self) -> &Id {
        &self.id
    }
    pub fn style(&self) -> &Style {
        &self.style
    }
    pub fn named(mut self, id: Id) -> Result<Self> {
        id.check()?;
        self.id = id;
        Ok(self)
    }
    pub fn ink(mut self, style: Style) -> Result<Self> {
        style.check()?;
        self.style = Rc::new(style);
        Ok(self)
    }
    pub fn line(a: Point, b: Point) -> Result<Self> {
        let [x, y] = sub(b, a);
        require(
            valid(a) && valid(b) && finite(x.hypot(y)),
            "line.length",
            x.hypot(y),
        )?;
        Self::new(Curve::Run(Run {
            mid: mix(a, b, 0.5),
            heading: y.atan2(x),
            turn: 0.,
            length: x.hypot(y),
        }))
    }
    pub fn point(at: Point, width: f64) -> Result<Self> {
        Self::line(at, at)?.ink(Style {
            width,
            ..Style::default()
        })
    }
    #[expect(
        clippy::self_named_constructors,
        reason = "The public constructor matches the TypeScript path vocabulary."
    )]
    pub fn path(v: &[Point], smooth: bool) -> Result<Self> {
        require(
            !v.is_empty() && v.len() <= LIMIT,
            "path.vertices.length",
            v.len(),
        )?;
        if v.len() <= 2 {
            return Self::line(v[0], v[v.len() - 1]);
        }
        if let Some(i) = v.iter().position(|&p| !valid(p)) {
            return Err(format!("path.vertices[{i}] = {:?}", v[i]));
        }
        Self::new(Curve::Knots(v.to_vec(), smooth))
    }
    pub fn polyline(v: &[Point]) -> Result<Self> {
        Self::path(v, false)
    }
    pub fn polygon(v: &[Point]) -> Result<Self> {
        require(
            !v.is_empty() && v.len() < LIMIT,
            "polygon.vertices.length",
            v.len(),
        )?;
        let mut p = v.to_vec();
        p.push(v[0]);
        Self::polyline(&p)
    }
    pub fn arc(centre: Point, radii: Point, start: f64, end: f64) -> Result<Self> {
        let sweep = (end - start).to_radians();
        require(
            valid(centre) && valid(radii) && radii.iter().all(|&x| x >= 0.),
            "arc.radius",
            format_args!("{radii:?}"),
        )?;
        require(
            finite(start) && finite(end) && sweep.abs() <= TAU * 1024.,
            "arc.sweep",
            end - start,
        )?;
        if radii[0] != radii[1] {
            return Self::new(Curve::Oval(centre, radii, start.to_radians(), sweep));
        }
        let angle = start.to_radians() + sweep / 2.;
        let length = sweep.abs() * radii[0];
        let mid = add(centre, dir(angle), radii[0]);
        require(valid(mid) && finite(length), "arc.length", length)?;
        Self::new(Curve::Run(Run {
            mid,
            heading: angle
                + if sweep == 0. {
                    0.
                } else {
                    sweep.signum() * PI / 2.
                },
            turn: sweep,
            length,
        }))
    }
    pub fn circle(at: Point, r: f64, start: f64) -> Result<Self> {
        Self::arc(at, [r, r], start, start + 360.)
    }
    pub fn ellipse(at: Point, r: Point, start: f64) -> Result<Self> {
        Self::arc(at, r, start, start + 360.)
    }
    pub fn rect([x, y]: Point, w: f64, h: f64, r: f64) -> Result<Self> {
        for n in [w, h, r] {
            require(finite(n) && n >= 0., "rect.dimension", n)?
        }
        let r = r.min(w / 2.).min(h / 2.);
        if r == 0. {
            return Self::polygon(&[[x, y], [x + w, y], [x + w, y + h], [x, y + h]]);
        }
        let mut v = Vec::new();
        for (centre, start) in [
            ([x + w - r, y + r], -90.),
            ([x + w - r, y + h - r], 0.),
            ([x + r, y + h - r], 90.),
            ([x + r, y + r], 180.),
        ] {
            v.push(Self::arc(centre, [r, r], start, start + 90.)?.curve)
        }
        v.push(Self::point([x + w - r, y], 1.)?.curve);
        Self::new(Curve::Many(v, true))
    }
    pub fn holes(&self, holes: &[Self]) -> Result<Self> {
        if holes.is_empty() {
            return Ok(self.clone());
        }
        require(holes.len() < LIMIT, "path.holes.length", holes.len())?;
        let parts = std::iter::once(self)
            .chain(holes)
            .map(|p| p.curve.clone())
            .collect();
        Self::new(Curve::Many(parts, false))?.ink(Style {
            rule: "evenodd".into(),
            ..self.style().clone()
        })
    }
    pub fn between(&self, b: &Self, t: f64, mode: Mode) -> Result<Self> {
        unit("between.t", t)?;
        if t == 0. {
            return Ok(self.clone());
        }
        if t == 1. {
            return Ok(Self {
                curve: b.curve.clone(),
                style: b.style.clone(),
                ..self.clone()
            });
        }
        let curve = match (mode, self.curve.run(), b.curve.run()) {
            (Mode::Bend, Some(x), Some(y)) => Curve::Run(x.bend(y, t)),
            _ => Curve::Blend(self.curve.clone(), b.curve.clone(), t, mode),
        };
        let mut p = self.with(curve)?;
        if !Rc::ptr_eq(&self.style, &b.style) {
            p.style = Rc::new(self.style.blend(&b.style, t)?)
        }
        Ok(p)
    }
    pub fn trim(&self, a: f64, b: f64) -> Result<Self> {
        unit("trim.start", a)?;
        unit("trim.end", b)?;
        require(a <= b, "trim.end", b)?;
        if a == 0. && b == 1. {
            return Ok(self.clone());
        }
        self.with(Curve::Slice(self.curve.clone(), [a, b]))
    }
    pub fn split(&self, count: usize) -> Result<Vec<Self>> {
        require(count > 0 && count <= LIMIT, "split.count", count)?;
        self.cuts(
            &(1..count)
                .map(|i| i as f64 / count as f64)
                .collect::<Vec<_>>(),
        )
    }
    pub fn cuts(&self, cuts: &[f64]) -> Result<Vec<Self>> {
        require(cuts.len() < LIMIT, "split.cuts.length", cuts.len())?;
        // Every sibling adds exactly one level. Charge the shared base once.
        self.curve.budget(1, &mut 131071)?;
        let mut chain = self.source.as_deref();
        let mut depth = 1;
        while let Some(s) = chain {
            depth += 1;
            require(depth <= 64, "split.source.depth", depth)?;
            chain = s.parent.as_deref();
        }
        let prefix = self.id.prefix();
        require(
            (prefix.len() + 8) * (cuts.len() + 1) <= 16 * 1024 * 1024,
            "split.id bytes",
            prefix.len(),
        )?;
        let mut a = 0.;
        cuts.iter()
            .copied()
            .chain([1.])
            .enumerate()
            .map(|(i, b)| {
                if !(a..=1.).contains(&b) {
                    return Err(format!("split.cuts[{i}] = {b}, expected at least {a}"));
                }
                let mut p = Self {
                    curve: Rc::new(Curve::Slice(self.curve.clone(), [a, b])),
                    id: Id::Text(format!("{prefix}/{i}")),
                    style: self.style.clone(),
                    source: None,
                };
                p.id.check()?;
                p.source = Some(Rc::new(Origin {
                    id: self.id.clone(),
                    range: [a, b],
                    parent: self.source.clone(),
                }));
                a = b;
                Ok(p)
            })
            .collect()
    }
    pub fn join(v: &[Self]) -> Result<Self> {
        require(
            !v.is_empty() && v.len() <= LIMIT,
            "join.items.length",
            v.len(),
        )?;
        let first = &v[0];
        let mut budget = 1_048_576;
        if let (Curve::Slice(base, _), Some(source)) = (&*first.curve, &first.source) {
            let mut end = 0.;
            let mut same = true;
            for p in v {
                let Curve::Slice(c, [a, b]) = &*p.curve else {
                    same = false;
                    break;
                };
                if !Rc::ptr_eq(c, base) {
                    c.budget(0, &mut budget)?
                }
                if p.source.as_ref().map(|s| &s.id) != Some(&source.id)
                    || *a != end
                    || (!Rc::ptr_eq(c, base) && c != base)
                {
                    same = false;
                    break;
                }
                end = *b;
            }
            if same && end == 1. {
                return Ok(Self {
                    curve: base.clone(),
                    id: source.id.clone(),
                    style: first.style.clone(),
                    source: source.parent.clone(),
                });
            }
        }
        let out = Self::new(Curve::Many(
            v.iter().map(|p| p.curve.clone()).collect(),
            true,
        ))?;
        for pair in v.windows(2) {
            let gap = norm(sub(pair[0].along(1., 1.)?.0, pair[1].along(0., 1.)?.0));
            require(gap < 1e-7, "join.gap", gap)?;
        }
        Ok(Self {
            style: first.style.clone(),
            ..out
        })
    }
}
