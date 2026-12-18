#![expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "One fixed numeric exchange buffer and at most 32768 handles per score."
)]
//! A short-lived table for one score, with a retained prefix for static
//! paths. The host writes inputs before a call and copies outputs before
//! the next call. No borrowed host address is dereferenced here.
use super::*;
use std::cell::RefCell;
const SLOTS: usize = 32768;
const BUFFER: usize = 3 * LIMIT + 8;
#[derive(Default)]
struct Table {
    paths: Vec<Path>,
    values: Vec<f64>,
    imports: usize,
}
thread_local! {static TABLE:RefCell<Table>=RefCell::new(Table::default())}
fn index(n: f64) -> Result<usize> {
    require(
        (0.0..=LIMIT as f64).contains(&n) && n.fract() == 0.,
        "wasm.index",
        n,
    )?;
    Ok(n as usize)
}
impl Table {
    fn put(&mut self, p: Path) -> Result<usize> {
        let id = self.paths.len();
        require(id < SLOTS, "wasm.paths", id + 1)?;
        self.paths.push(p);
        Ok(id)
    }
    fn get(&self, n: f64) -> Result<&Path> {
        self.paths
            .get(index(n)?)
            .ok_or_else(|| format!("wasm.handle = {n}"))
    }
    fn call(&mut self, op: u32, n: usize) -> Result<usize> {
        require(n <= self.values.len(), "wasm.arguments", n)?;
        let v = &self.values[..n];
        let at = |i: usize| {
            v.get(i)
                .copied()
                .ok_or_else(|| format!("wasm.argument[{i}] absent"))
        };
        let point = |i| -> Result<Point> { Ok([at(i)?, at(i + 1)?]) };
        let first = || self.get(at(0)?);
        let p = match op {
            0 => {
                let keep = index(at(0)?)?;
                require(keep <= self.paths.len(), "wasm.keep", keep)?;
                self.paths.truncate(keep);
                if keep == 0 {
                    self.imports = 0;
                }
                return Ok(keep);
            }
            1 => Path::line(point(0)?, point(2)?)?,
            2 => Path::point(point(0)?, at(2)?)?,
            3 => Path::arc(point(0)?, [at(2)?; 2], at(3)?, at(4)?)?,
            4 => {
                require(n.is_multiple_of(2) && n <= 4096, "wasm.knots", n)?;
                Path::path(v.as_chunks::<2>().0, true)?
            }
            5 => first()?.between(
                self.get(at(1)?)?,
                at(2)?,
                if at(3)? == 0. {
                    Mode::Bend
                } else {
                    Mode::Straight
                },
            )?,
            6 => first()?.trim(at(1)?, at(2)?)?,
            7 => {
                let p = first()?;
                let len = if at(1)? == 0. { n - 1 } else { index(at(1)?)? };
                let start = self.paths.len();
                require(start + len <= SLOTS, "wasm.split", len)?;
                let ps = if at(1)? == 0. {
                    p.cuts(&v[2..])?
                } else {
                    p.split(len)?
                };
                self.paths.extend(ps);
                return Ok(start);
            }
            8 => {
                require(n <= SLOTS, "wasm.join", n)?;
                let paths = v
                    .iter()
                    .map(|&i| self.get(i).cloned())
                    .collect::<Result<Vec<_>>>()?;
                Path::join(&paths)?
            }
            9 => {
                let p = first()?;
                let mut style = p.style().clone();
                let c = at(1)?;
                require((0.0..=16777215.).contains(&c), "wasm.stroke", c)?;
                style.stroke = Some(format!("#{:06x}", c as u32));
                if at(2)? != -1. {
                    style.width = at(2)?;
                }
                p.clone().ink(style)?
            }
            10 => {
                let (p, d, a) = first()?.along(at(1)?, 1.)?;
                self.values[..5].copy_from_slice(&[p[0], p[1], d[0], d[1], a]);
                return Ok(5);
            }
            11 => {
                self.values[0] = first()?.length(1.)?;
                return Ok(1);
            }
            12 => {
                let p = first()?;
                let strips = p.flatten(at(1)?)?;
                let width = p.style().width;
                let rgb = p
                    .style()
                    .stroke
                    .as_deref()
                    .and_then(|s| s.strip_prefix('#'))
                    .and_then(|s| u32::from_str_radix(s, 16).ok())
                    .unwrap_or(0);
                let mut data = vec![width, rgb as f64];
                for row in strips {
                    data.push(row.len() as f64);
                    data.extend(row.into_iter().flatten())
                }
                require(data.len() <= self.values.len(), "wasm.output", data.len())?;
                self.values[..data.len()].copy_from_slice(&data);
                return Ok(data.len());
            }
            // Persistence is separate from frame evaluation. Cap cumulative
            // imported bytes until a full reset, even for tiny contours.
            13 => {
                require(
                    self.imports + n <= 1024 * 1024,
                    "wasm.import.bytes",
                    self.imports + n,
                )?;
                let mut bytes = Vec::with_capacity(n);
                for &b in v {
                    require((0.0..=255.).contains(&b) && b.fract() == 0., "wasm.byte", b)?;
                    bytes.push(b as u8);
                }
                let path = Path::load(&bytes)?;
                self.imports += n;
                path
            }
            14 => {
                let json = first()?.save()?;
                require(json.len() <= BUFFER, "wasm.record.bytes", json.len())?;
                for (slot, b) in self.values.iter_mut().zip(json.bytes()) {
                    *slot = f64::from(b)
                }
                return Ok(json.len());
            }
            15 => {
                let p = first()?;
                let id = match at(1)? {
                    0. => {
                        let value = at(2)?;
                        require(
                            value.fract() == 0. && value.abs() < 9007199254740992.,
                            "path.id",
                            value,
                        )?;
                        Id::Number(value as i64)
                    }
                    1. => {
                        require(n <= 4098, "path.id.bytes", n - 2)?;
                        let mut bytes = Vec::with_capacity(n - 2);
                        for &c in &v[2..] {
                            require(
                                (0.0..=255.).contains(&c) && c.fract() == 0.,
                                "path.id.byte",
                                c,
                            )?;
                            bytes.push(c as u8)
                        }
                        Id::Text(String::from_utf8(bytes).map_err(|_| "path.id UTF-8")?)
                    }
                    kind => return Err(format!("path.id.kind = {kind}")),
                };
                p.clone().named(id)?
            }
            16 => {
                let p = first()?.clone();
                let zoom = at(1)?;
                let size = (n - 2) * 4;
                let (request, out) = self.values.split_at_mut(n);
                p.along_into(&request[2..], zoom, out)?;
                return Ok(size);
            }
            17 => {
                let zoom = at(0)?;
                require(
                    (n - 1).is_multiple_of(4) && n <= 4 * 4096 + 1,
                    "wasm.pairs",
                    n,
                )?;
                let mut pairs = Vec::with_capacity((n - 1) / 4);
                for &[a, b, t, mode] in v[1..].as_chunks::<4>().0 {
                    let lookup = |x| {
                        self.paths
                            .get(index(x)?)
                            .ok_or_else(|| format!("wasm.handle = {x}"))
                    };
                    pairs.push((
                        lookup(a)?,
                        lookup(b)?,
                        t,
                        match mode {
                            0. => Mode::Bend,
                            1. => Mode::Straight,
                            _ => return Err(format!("between.mode = {mode}")),
                        },
                    ));
                }
                return sample_between(&pairs, zoom, &mut self.values);
            }
            _ => return Err(format!("wasm.operation = {op}")),
        };
        self.put(p)
    }
}
// SAFETY: These exports have unique names in this standalone module.
#[unsafe(no_mangle)]
pub extern "C" fn path_buffer() -> *mut f64 {
    TABLE.with_borrow_mut(|t| {
        t.values.resize(BUFFER, 0.);
        t.values.as_mut_ptr()
    })
}
// SAFETY: The host supplies only scalar arguments. Invalid handles and
// counts are rejected before indexing. A negative result encodes a UTF-8
// error in the same exchange buffer, one byte per numeric entry.
#[unsafe(no_mangle)]
pub extern "C" fn path_call(op: u32, count: usize) -> i32 {
    TABLE.with_borrow_mut(|t| {
        if t.values.len() != BUFFER {
            return -1;
        }
        match t.call(op, count) {
            Ok(n) => n as i32,
            Err(e) => {
                let n = e.len().min(BUFFER);
                for (slot, b) in t.values.iter_mut().zip(e.bytes()) {
                    *slot = f64::from(b)
                }
                -(n as i32)
            }
        }
    })
}
