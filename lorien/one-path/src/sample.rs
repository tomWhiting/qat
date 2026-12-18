#![expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "Adaptive sampling needs variable contour buffers. Each path is capped at 65536 vertices and the traversal has a separate work budget."
)]
use super::*;
fn count(r: f64, sweep: f64, tol: f64) -> Result<usize> {
    let step = if r == 0. {
        PI / 8.
    } else {
        (4. * (tol / (2. * r)).min(0.5).sqrt().asin()).min(PI / 8.)
    };
    let n = (sweep.abs() / step).ceil().max(1.);
    require(n < LIMIT as f64, "flatten.vertices", n + 1.)?;
    let n = n as usize;
    let n = if sweep != 0. && sweep % TAU == 0. {
        n.next_multiple_of(4)
    } else {
        n
    };
    require(n < LIMIT, "flatten.vertices", n + 1)?;
    Ok(n)
}
fn cubic(out: &mut Vec<Point>, [a, b, c, d]: [Point; 4], tol: f64, depth: u32) -> Result<()> {
    require(depth < 32, "flatten.cubicDepth", depth)?;
    require(out.len() < LIMIT, "flatten.vertices", out.len() + 1)?;
    if norm(sub(b, mix(a, d, 1. / 3.))).max(norm(sub(c, mix(a, d, 2. / 3.)))) <= tol {
        out.push(d);
        return Ok(());
    }
    let ab = mix(a, b, 0.5);
    let bc = mix(b, c, 0.5);
    let cd = mix(c, d, 0.5);
    let l = mix(ab, bc, 0.5);
    let r = mix(bc, cd, 0.5);
    let m = mix(l, r, 0.5);
    cubic(out, [a, ab, l, m], tol, depth + 1)?;
    cubic(out, [m, r, cd, d], tol, depth + 1)
}
fn smooth(v: &[Point], tol: f64) -> Result<Vec<Point>> {
    let mut out = vec![v[0]];
    let closed = v.first() == v.last();
    for i in 1..v.len() {
        let a = v[i - 1];
        let d = v[i];
        let prev = if i > 1 {
            v[i - 2]
        } else if closed {
            v[v.len() - 2]
        } else {
            a
        };
        let next = if i + 1 < v.len() {
            v[i + 1]
        } else if closed {
            v[1]
        } else {
            d
        };
        cubic(
            &mut out,
            [
                a,
                add(a, sub(d, prev), 1. / 6.),
                add(d, sub(a, next), 1. / 6.),
                d,
            ],
            tol,
            0,
        )?;
    }
    Ok(out)
}
struct Measure<'a> {
    v: &'a [Point],
    stops: Vec<f64>,
    length: f64,
}
impl<'a> Measure<'a> {
    fn new(v: &'a [Point]) -> Self {
        let mut stops = Vec::with_capacity(v.len());
        stops.push(0.);
        let mut length = 0.;
        for ab in v.windows(2) {
            length += norm(sub(ab[0], ab[1]));
            stops.push(length)
        }
        if length > 0. {
            for s in &mut stops {
                *s /= length
            }
        } else {
            stops[v.len() - 1] = 1.
        }
        Self { v, stops, length }
    }
    fn at(&self, t: f64) -> (Point, Point) {
        let i = self
            .stops
            .partition_point(|&s| s <= t)
            .clamp(1, self.v.len() - 1);
        let (a, b) = (self.v[i - 1], self.v[i]);
        let d = self.stops[i] - self.stops[i - 1];
        (
            if t == 1. {
                b
            } else if d == 0. {
                a
            } else {
                mix(a, b, (t - self.stops[i - 1]) / d)
            },
            sub(b, a),
        )
    }
    fn average(&self) -> Point {
        if self.length == 0. {
            return self.v[0];
        }
        let sum = self.v.windows(2).fold([0., 0.], |s, v| {
            add(s, mix(v[0], v[1], 0.5), norm(sub(v[0], v[1])))
        });
        add([0., 0.], sum, 1. / self.length)
    }
}
fn locate(rows: &[Measure], t: f64) -> Result<(Point, Point)> {
    let mut at = t * rows.iter().map(|r| r.length).sum::<f64>();
    for (i, r) in rows.iter().enumerate() {
        if at < r.length || i + 1 == rows.len() {
            return Ok(r.at(if r.length == 0. {
                0.
            } else {
                (at / r.length).min(1.)
            }));
        }
        at -= r.length;
    }
    Err("along.contours.length = 0".into())
}
fn slice(strips: Strips, [a, b]: Point) -> Result<Strips> {
    let rows: Vec<_> = strips.iter().map(|v| Measure::new(v)).collect();
    if a == b {
        let p = locate(&rows, a)?.0;
        return Ok(vec![vec![p, p]]);
    }
    let total = rows.iter().map(|r| r.length).sum::<f64>();
    if total == 0. {
        return Ok(strips);
    }
    let mut pos = 0.;
    let mut out = vec![];
    for r in rows {
        if r.length == 0. {
            continue;
        }
        let lo = ((a * total - pos) / r.length).max(0.);
        let hi = ((b * total - pos) / r.length).min(1.);
        pos += r.length;
        if lo >= hi {
            continue;
        }
        let mut v = vec![r.at(lo).0];
        v.extend(
            r.stops
                .iter()
                .zip(r.v)
                .filter_map(|(&s, &p)| (s > lo && s < hi).then_some(p)),
        );
        v.push(r.at(hi).0);
        out.push(v)
    }
    Ok(out)
}
fn blend(a: &[Point], b: &[Point], t: f64, mode: Mode) -> Result<Vec<Point>> {
    let x = Measure::new(a);
    let y = Measure::new(b);
    let mut stops = x.stops.clone();
    stops.extend_from_slice(&y.stops);
    stops.sort_unstable_by(f64::total_cmp);
    stops.dedup();
    require(stops.len() <= LIMIT, "between.stops.length", stops.len())?;
    if mode == Mode::Straight || x.length == 0. || y.length == 0. {
        return Ok(stops
            .iter()
            .map(|&s| mix(x.at(s).0, y.at(s).0, t))
            .collect());
    }
    let mut turns = Vec::with_capacity(stops.len());
    let mut prev = 0.;
    let mut mean = 0.;
    for uv in stops.windows(2) {
        let mid = (uv[0] + uv[1]) / 2.;
        let [ax, ay] = x.at(mid).1;
        let [bx, by] = y.at(mid).1;
        let angle = ay.atan2(ax);
        prev += nearest(by.atan2(bx) - angle - prev);
        let d = uv[1] - uv[0];
        mean += d * prev;
        turns.push((angle, prev, d));
    }
    let offset = nearest(mean) - mean;
    let mut p = [0., 0.];
    let mut out = vec![p];
    for (angle, turn, d) in turns {
        p = add(
            p,
            dir(angle + (turn + offset) * t),
            d * lerp(x.length, y.length, t),
        );
        out.push(p)
    }
    let shift = sub(
        mix(x.average(), y.average(), t),
        Measure::new(&out).average(),
    );
    for p in &mut out {
        *p = add(*p, shift, 1.)
    }
    Ok(out)
}
impl Curve {
    fn sample(&self, tol: f64, left: &mut usize) -> Result<Strips> {
        let strips = if let Some(r) = self.run() {
            let n = if r.turn == 0. {
                1
            } else {
                count(r.length / r.turn.abs(), r.turn, tol)?
            };
            let mut v: Vec<_> = (0..=n).map(|i| r.at(i as f64 / n as f64)).collect();
            if r.turn != 0. && r.turn % TAU == 0. {
                v[n] = v[0]
            }
            vec![v]
        } else {
            match self {
                Self::Run(_) => return Err("flatten.run invalid".into()),
                Self::Oval([x, y], [a, b], start, sweep) => {
                    let n = count(a.max(*b), *sweep, tol)?;
                    let mut v: Vec<_> = (0..=n)
                        .map(|i| {
                            let rad = start + sweep * i as f64 / n as f64;
                            [x + a * rad.cos(), y + b * rad.sin()]
                        })
                        .collect();
                    if sweep % TAU == 0. {
                        v[n] = v[0]
                    }
                    vec![v]
                }
                Self::Knots(v, yes) => vec![if *yes { smooth(v, tol)? } else { v.clone() }],
                Self::Slice(c, range) => slice(c.sample(tol, left)?, *range)?,
                Self::Many(parts, connect) => {
                    let mut all = vec![];
                    let mut total = 0;
                    for p in parts {
                        for v in p.sample(tol, left)? {
                            total += v.len();
                            require(total <= LIMIT, "flatten.vertices", total)?;
                            all.push(v)
                        }
                    }
                    if *connect { vec![all.concat()] } else { all }
                }
                Self::Blend(a, b, t, mode) => {
                    let x = a.sample(tol, left)?;
                    let y = b.sample(tol, left)?;
                    let mut out = vec![];
                    for i in 0..x.len().max(y.len()) {
                        let v = match (x.get(i), y.get(i)) {
                            (Some(u), Some(v)) => blend(u, v, *t, *mode)?,
                            (Some(u), None) => {
                                blend(u, &[Measure::new(u).average(); 2], *t, *mode)?
                            }
                            (None, Some(v)) => {
                                blend(&[Measure::new(v).average(); 2], v, *t, *mode)?
                            }
                            _ => return Err("between.contours empty".into()),
                        };
                        out.push(v)
                    }
                    out
                }
            }
        };
        let n = strips.iter().map(Vec::len).sum::<usize>();
        require((2..=LIMIT).contains(&n), "flatten.vertices", n)?;
        *left = left
            .checked_sub(n)
            .ok_or("flatten.sample budget exceeds 1048576")?;
        require(
            strips
                .iter()
                .all(|v| v.len() >= 2 && v.iter().copied().all(valid)),
            "flatten.invalid vertices",
            n,
        )?;
        Ok(strips)
    }
}
impl Path {
    pub fn flatten(&self, zoom: f64) -> Result<Strips> {
        require(zoom.is_finite() && zoom > 0., "flatten.zoom", zoom)?;
        self.curve.sample(0.08 / zoom, &mut 1_048_576)
    }
    pub fn length(&self, zoom: f64) -> Result<f64> {
        require(zoom.is_finite() && zoom > 0., "length.zoom", zoom)?;
        if let Some(r) = self.curve.run() {
            return Ok(r.length);
        }
        Ok(self
            .flatten(zoom)?
            .iter()
            .map(|v| Measure::new(v).length)
            .sum())
    }
    /// Write x, y, unit tangent x and y in request order. Measurement
    /// lasts for this call only. No ordering or uniform spacing required.
    pub fn along_into(&self, ts: &[f64], zoom: f64, out: &mut [f64]) -> Result<()> {
        require(ts.len() <= LIMIT, "along.count", ts.len())?;
        require(out.len() >= 4 * ts.len(), "along.output", out.len())?;
        require(zoom.is_finite() && zoom > 0., "along.zoom", zoom)?;
        for &t in ts {
            unit("along.t", t)?;
        }
        if ts.is_empty() {
            return Ok(());
        }
        let run = self.curve.run();
        let strips;
        let rows = if run.is_none() {
            strips = self.flatten(zoom)?;
            // Keep scalar subtraction order at seams, even for tiny contours.
            // Bound contour visits separately from flattening work.
            let visits = strips.len() * ts.len();
            require(visits <= 1_048_576, "along.contourVisits", visits)?;
            strips.iter().map(|v| Measure::new(v)).collect::<Vec<_>>()
        } else {
            vec![]
        };
        for (&t, slot) in ts.iter().zip(out.as_chunks_mut::<4>().0) {
            let ([x, y], v) = if let Some(r) = run {
                r.along(t)
            } else {
                locate(&rows, t)?
            };
            let [u, w] = normalized(v);
            slot.copy_from_slice(&[x, y, u, w]);
        }
        Ok(())
    }
    pub fn along(&self, t: f64, zoom: f64) -> Result<(Point, Point, f64)> {
        unit("along.t", t)?;
        require(zoom.is_finite() && zoom > 0., "along.zoom", zoom)?;
        let (p, v) = if let Some(r) = self.curve.run() {
            r.along(t)
        } else {
            let strips = self.flatten(zoom)?;
            let rows: Vec<_> = strips.iter().map(|v| Measure::new(v)).collect();
            locate(&rows, t)?
        };
        Ok((
            p,
            normalized(v),
            (v[1].atan2(v[0]).to_degrees() + 360.) % 360.,
        ))
    }
}
fn normalized(v: Point) -> Point {
    let len = norm(v);
    if len == 0. {
        [0., 0.]
    } else {
        [v[0] / len, v[1] / len]
    }
}
impl Run {
    fn along(self, t: f64) -> (Point, Point) {
        (
            self.at(t),
            if self.length == 0. {
                [0., 0.]
            } else {
                dir(self.heading + (t - 0.5) * self.turn)
            },
        )
    }
}
#[derive(Clone, Debug)]
pub struct Transform {
    pub translate: Point,
    pub scale: f64,
    pub rotate: f64,
    pub opacity: f64,
    pub clip: Option<Path>,
}
impl Default for Transform {
    fn default() -> Self {
        Self {
            translate: [0., 0.],
            scale: 1.,
            rotate: 0.,
            opacity: 1.,
            clip: None,
        }
    }
}
#[derive(Clone, Debug)]
pub struct Node {
    children: Vec<Node>,
    transform: Transform,
    path: Option<Path>,
    depth: usize,
    count: usize,
}
impl From<Path> for Node {
    fn from(p: Path) -> Self {
        Self {
            children: vec![],
            transform: Transform::default(),
            path: Some(p),
            depth: 0,
            count: 1,
        }
    }
}
impl Node {
    pub fn group(children: Vec<Self>, transform: Transform) -> Result<Self> {
        let depth = 1 + children.iter().map(|n| n.depth).max().unwrap_or(0);
        require(depth < 64, "group.depth", depth)?;
        let count = children
            .iter()
            .try_fold(1usize, |n, c| n.checked_add(c.count))
            .ok_or("group count overflow")?;
        require(count <= LIMIT, "group.count", count)?;
        unit("group.opacity", transform.opacity)?;
        require(
            valid(transform.translate) && finite(transform.scale) && finite(transform.rotate),
            "group.transform",
            transform.scale,
        )?;
        Ok(Self {
            children,
            transform,
            path: None,
            depth,
            count,
        })
    }
    pub fn children(&self) -> &[Self] {
        &self.children
    }
    pub fn transform(&self) -> &Transform {
        &self.transform
    }
    pub fn path(&self) -> Option<&Path> {
        self.path.as_ref()
    }
    pub fn bounds(&self, stroke: bool) -> Result<Option<[f64; 4]>> {
        let mut b = [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ];
        self.visit([0., 0.], 0., 1., stroke, &mut b, &mut 1_048_576)?;
        Ok((b[0] != f64::INFINITY).then_some(b))
    }
    fn visit(
        &self,
        pos: Point,
        angle: f64,
        k: f64,
        stroke: bool,
        b: &mut [f64; 4],
        left: &mut usize,
    ) -> Result<()> {
        let rotate = |[x, y]: Point| {
            [
                pos[0] + k * angle.cos() * x - k * angle.sin() * y,
                pos[1] + k * angle.sin() * x + k * angle.cos() * y,
            ]
        };
        if let Some(p) = &self.path {
            let pen = p.style();
            let mut r = if stroke && pen.stroke.is_some() {
                pen.width / 2. * if pen.scale_stroke { k.abs() } else { 1. }
            } else {
                0.
            };
            r *= (if pen.cap == "square" {
                2f64.sqrt()
            } else {
                1.0
            })
            .max(if pen.join == "miter" {
                pen.miter_limit
            } else {
                1.
            });
            for pt in p
                .curve
                .sample(0.08 / k.abs().max(1.), left)?
                .into_iter()
                .flatten()
            {
                let [x, y] = rotate(pt);
                require(valid([x, y]) && r.is_finite(), "bounds.scale", k)?;
                b[0] = b[0].min(x - r);
                b[1] = b[1].min(y - r);
                b[2] = b[2].max(x + r);
                b[3] = b[3].max(y + r)
            }
        } else {
            let tr = &self.transform;
            for c in &self.children {
                c.visit(
                    rotate(tr.translate),
                    angle + tr.rotate.to_radians(),
                    k * tr.scale,
                    stroke,
                    b,
                    left,
                )?
            }
        }
        Ok(())
    }
}

// The chord of a circular run rotates by one fixed angle at every step.
// Restart from the analytic curve every 32 points to bound roundoff.
// Preserve exact ends and use direct evaluation at extreme scales.
impl Run {
    fn write(self, zoom: f64, out: &mut [f64]) -> Result<usize> {
        let n = if self.turn == 0. {
            1
        } else {
            count(self.length / self.turn.abs(), self.turn, 0.08 / zoom)?
        };
        let size = 2 + 2 * (n + 1);
        require(size <= out.len(), "between.output", size)?;
        out[0] = 1.;
        out[1] = (n + 1) as f64;
        let vertices = out[2..size].as_chunks_mut::<2>().0;
        let direct =
            n < 5 || self.heading.abs() > 1e4 || (self.length + norm(self.mid)) * zoom > 1e8;
        if direct {
            for (i, p) in vertices.iter_mut().enumerate() {
                *p = self.at(i as f64 / n as f64);
            }
        } else {
            let delta = self.turn / n as f64;
            let (sin, cos) = delta.sin_cos();
            let chord = self.length / n as f64 * sinc(delta * 0.5);
            for (j, block) in vertices[..n].chunks_mut(32).enumerate() {
                let t = (j * 32) as f64 / n as f64;
                let mut p = self.at(t);
                let [u, v] = dir(self.heading + (t - 0.5) * self.turn + 0.5 * delta);
                let (mut dx, mut dy) = (chord * u, chord * v);
                for q in block {
                    *q = p;
                    p = [p[0] + dx, p[1] + dy];
                    (dx, dy) = (dx * cos - dy * sin, dy * cos + dx * sin);
                }
            }
            vertices[n] = self.at(1.);
        }
        if self.turn != 0. && self.turn % TAU == 0. {
            vertices[n] = vertices[0]
        }
        require(
            vertices.iter().copied().all(valid),
            "flatten.invalid vertices",
            n + 1,
        )?;
        Ok(size)
    }
}

/// Evaluate geometry only. Each path starts with a contour count, then
/// each contour has a point count and interleaved x,y. Only the returned
/// prefix is valid on success. Discard scratch contents on any error.
pub fn sample_between(
    pairs: &[(&Path, &Path, f64, Mode)],
    zoom: f64,
    out: &mut [f64],
) -> Result<usize> {
    require(zoom.is_finite() && zoom > 0., "flatten.zoom", zoom)?;
    require(pairs.len() <= LIMIT, "between.count", pairs.len())?;
    let mut used = 0;
    let mut left = 1_048_576usize;
    for &(a, b, t, mode) in pairs {
        unit("between.t", t)?;
        let run = if t == 0. {
            a.curve.run()
        } else if t == 1. {
            b.curve.run()
        } else if mode == Mode::Bend {
            a.curve.run().zip(b.curve.run()).map(|(x, y)| x.bend(y, t))
        } else {
            None
        };
        if let Some(r) = run {
            let size = r.write(zoom, &mut out[used..])?;
            left = left
                .checked_sub((size - 2) / 2)
                .ok_or("between.sample budget exceeds 1048576")?;
            used += size;
        } else {
            let rows = a
                .between(b, t, mode)?
                .curve
                .sample(0.08 / zoom, &mut left)?;
            let size = 1 + rows.iter().map(|v| 1 + 2 * v.len()).sum::<usize>();
            require(used + size <= out.len(), "between.output", used + size)?;
            out[used] = rows.len() as f64;
            used += 1;
            for row in rows {
                out[used] = row.len() as f64;
                used += 1;
                let flat = row.as_flattened();
                out[used..used + flat.len()].copy_from_slice(flat);
                used += flat.len();
            }
        }
    }
    Ok(used)
}
