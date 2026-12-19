//! Relay alone loads these buffers. Each submission describes descendants of
//! the working view. Only the accepted packet can supply the three GPU batches.
#![deny(unsafe_code)]
use lorien::{Error, Motion, Placement, Point, Slot, Target, Trace};
use std::cell::RefCell;
use std::ptr;

const SITES: usize = 384;
const WORDS: usize = 131_072;
const STROKES: usize = 4096;
const TRIANGLES: usize = 3 * 261;
const GLYPHS: usize = 8192;
// The view and six stations. Their slots survive changes in draw order,
// focus, the number of labels and the number of samples in a route.
const PARTS: usize = 7;

#[repr(C)]
struct Packet {
    strokes: u32,
    triangles: u32,
    glyphs: u32,
    behind: u32,
    ink: [[f32; 8]; STROKES],
    fills: [[f32; 15]; TRIANGLES],
    text: [[f32; 12]; GLYPHS],
}

impl Packet {
    #[expect(
        clippy::large_stack_arrays,
        reason = "Only a constant initializer for static packet storage."
    )]
    const EMPTY: Self = Self {
        strokes: 0,
        triangles: 0,
        glyphs: 0,
        behind: 0,
        ink: [[0.; 8]; STROKES],
        fills: [[0.; 15]; TRIANGLES],
        text: [[0.; 12]; GLYPHS],
    };

    const fn reset(&mut self) {
        self.strokes = 0;
        self.triangles = 0;
        self.glyphs = 0;
        self.behind = 0;
    }
}

// The geometry has already passed the coordinate budget. Narrow only for upload.
#[expect(
    clippy::cast_possible_truncation,
    reason = "WebGPU consumes float32 vertices."
)]
const fn gpu(n: f64) -> f32 {
    n as f32
}

fn take<const N: usize>(input: &mut &[f64]) -> Result<[f64; N], Error> {
    let (chunk, tail) = input.split_first_chunk().ok_or(Error::Capacity)?;
    if chunk.iter().any(|x| x.abs() > 1e12 || !x.is_finite()) {
        return Err(Error::Coordinate);
    }
    *input = tail;
    Ok(*chunk)
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "Exact round-trip and bounds checked before use."
)]
fn integer(n: f64, max: u32) -> Result<u32, Error> {
    let value = n as u32;
    if !n.is_finite() || value > max || (f64::from(value) - n).abs() > 0. {
        return Err(Error::Outside);
    }
    Ok(value)
}

fn colour(value: f64) -> Result<[f32; 3], Error> {
    let [_, r, g, b] = integer(value, 0xff_ffff)?.to_be_bytes();
    Ok([r, g, b].map(|n| f32::from(n) / 255.))
}

fn row<'a, T>(rows: &'a mut [T], used: &mut u32) -> Result<&'a mut T, Error> {
    let out = rows.get_mut(*used as usize).ok_or(Error::Capacity)?;
    *used += 1;
    Ok(out)
}

struct View {
    width: f64,
    height: f64,
    top: f64,
}

impl Packet {
    fn path(
        &mut self,
        site: Placement<'_>,
        input: &mut &[f64],
        view: &View,
        fill: bool,
    ) -> Result<(), Error> {
        let [diameter, rgb, count] = take(input)?;
        let [red, green, blue] = colour(rgb)?;
        let n = integer(count, 261)? as usize;
        if n == 0 || diameter < 0. {
            return Err(Error::Coordinate);
        }
        let mut points = [Point::default(); 261];
        for p in &mut points[..n] {
            let [x, y] = take(input)?;
            *p = Point::new(x, y);
        }
        let path = Trace::<261>::through(&points[..n])?;
        let centre = site.point();
        let start = if fill {
            if n < 4 || points[0] != points[n - 1] {
                return Err(Error::Open);
            }
            site.branch(points[0], 1.)?
        } else {
            site
        };
        let mut prev = start.point();
        let mut result = Ok(());
        let mut first = true;
        let width = diameter * site.separation();
        start.follow(path.line(), 1., |tip| {
            let p = tip.point();
            if first && n > 1 {
                first = false;
                return;
            }
            if result.is_err() {
                return;
            }
            if fill {
                result = row(&mut self.fills, &mut self.triangles).map(|triangle| {
                    for (vertex, at) in triangle
                        .as_chunks_mut::<5>()
                        .0
                        .iter_mut()
                        .zip([centre, prev, p])
                    {
                        vertex.copy_from_slice(&[
                            gpu(at.x),
                            gpu(at.y + view.top),
                            red,
                            green,
                            blue,
                        ]);
                    }
                });
            } else if width > 0.
                && prev.x.max(p.x) >= -width
                && prev.y.max(p.y) >= -width
                && prev.x.min(p.x) <= view.width + width
                && prev.y.min(p.y) <= view.height + width
            {
                result = row(&mut self.ink, &mut self.strokes).map(|out| {
                    *out = [
                        gpu(prev.x),
                        gpu(prev.y),
                        gpu(p.x),
                        gpu(p.y),
                        gpu(width / 2.),
                        red,
                        green,
                        blue,
                    ];
                });
            }
            prev = p;
        })?;
        result
    }

    fn quad(&mut self, site: Placement<'_>, input: &mut &[f64], top: f64) -> Result<(), Error> {
        let [dx, dy, w, h, rgb, id, left, upper, right, bottom] = take(input)?;
        let [red, green, blue] = colour(rgb)?;
        if id.to_bits() != (-1f64).to_bits() {
            integer(id, 1023)?;
        }
        if w <= 0. || h <= 0. || left > right || upper > bottom {
            return Err(Error::Coordinate);
        }
        if site.separation() == 0. {
            return Ok(());
        }
        let at = site.point();
        *row(&mut self.text, &mut self.glyphs)? = [
            gpu(at.x + dx),
            gpu(at.y + top + dy),
            gpu(w),
            gpu(h),
            red,
            green,
            blue,
            gpu(id),
            gpu(left),
            gpu(upper),
            gpu(right),
            gpu(bottom),
        ];
        Ok(())
    }

    fn compose(
        &mut self,
        slots: &[Slot<'_>; PARTS],
        base: f64,
        mut input: &[f64],
        view: &View,
    ) -> Result<(), Error> {
        self.reset();
        let mut sites = [slots[0].ink(); SITES];
        let mut used = 1;
        while !input.is_empty() {
            let [tag] = take(&mut input)?;
            let op = integer(tag, 5)?;
            if op == 5 {
                self.behind = self.strokes;
                continue;
            }
            // Addresses use the full exact integer range, independently of
            // the coordinate budget. A token is valid for one packet only.
            let (&address, rest) = input.split_first().ok_or(Error::Capacity)?;
            input = rest;
            let i = integer(address - base, 1023)? as usize;
            let site = if i >= SITES {
                let part = slots.get(i - SITES + 1).ok_or(Error::Unrelated)?;
                if part.separation() == 0. {
                    return Err(Error::Unrelated);
                }
                part.ink()
            } else {
                *sites[..used].get(i).ok_or(Error::Unrelated)?
            };
            if op == 1 {
                let [x, y, t] = take(&mut input)?;
                *sites.get_mut(used).ok_or(Error::Capacity)? = site.branch(Point::new(x, y), t)?;
                used += 1;
            } else if i == 0 {
                return Err(Error::Unrelated);
            } else {
                match op {
                    2 => self.path(site, &mut input, view, false)?,
                    3 => self.path(site, &mut input, view, true)?,
                    4 => self.quad(site, &mut input, view.top)?,
                    _ => return Err(Error::Unrelated),
                }
            }
        }
        if self.strokes | self.triangles | self.glyphs == 0 {
            return Err(Error::Unrelated);
        }
        Ok(())
    }
}

struct Surface {
    base: f64,
    pending: bool,
    current: usize,
    motion: Option<Motion<PARTS>>,
    size: [f64; 3],
    overview: bool,
}

impl Surface {
    #[expect(
        clippy::float_cmp,
        reason = "The retained presentation uses the exact viewport coordinates."
    )]
    fn submit(
        &mut self,
        ticket: f64,
        mut input: &[f64],
        view: &View,
    ) -> Result<*const Packet, Error> {
        if !self.pending || ticket.to_bits() != self.base.to_bits() {
            return Err(Error::Unrelated);
        }
        self.pending = false;
        if ![view.width, view.height, view.top]
            .iter()
            .all(|n| (0.0..=1e6).contains(n))
            || view.width == 0.
            || view.height == 0.
        {
            return Err(Error::Coordinate);
        }
        let position = Point::new(view.width / 2., view.height / 2.);
        let size = [view.width, view.height, view.top];
        let mut home = [Target::Joined(0); PARTS];
        home[0] = Target::At(position);
        let mut end = home;
        let mut progress = 1.;
        let overview = matches!(input, [6., ..]);
        if overview {
            [_, progress] = take(&mut input)?;
            for i in 1..PARTS {
                let [x, y, u, v] = take(&mut input)?;
                home[i] = Target::At(Point::new(x, y));
                end[i] = Target::At(Point::new(u, v));
            }
        }
        let plan = Motion::from_point(position)?.to(home)?.to(end)?;
        let index = 1 - self.current;
        // Coordinates belong to a particular viewport. A new layout or a
        // newly mounted overview replaces history only after a good packet.
        let remount = self.size != size || self.overview != overview;
        let mut fresh = None;
        let last = if remount {
            &mut fresh
        } else {
            &mut self.motion
        };
        let output = PACKETS.with_borrow_mut(|packets| {
            let scratch = &mut packets[index];
            // A return may settle between frames. Sample the previous
            // leg at its source before starting another one.
            if overview
                && home == end
                && let Some(old) = last
                && old.at(0.)? == plan.at(0.)?
                && old.at(1.)? != plan.at(1.)?
            {
                plan.at(progress)?;
                old.present(0., |slots| scratch.compose(&slots, ticket, input, view))?;
            } else {
                plan.present_after(last, progress, |slots| {
                    scratch.compose(&slots, ticket, input, view)
                })?;
            }
            Ok::<_, Error>(ptr::from_ref(scratch))
        })?;
        if remount {
            self.motion = fresh;
        }
        self.overview = overview;
        self.current = index;
        self.size = size;
        Ok(output)
    }
}

thread_local! {
    static INPUT: RefCell<[f64;WORDS]> = const { RefCell::new([0.;WORDS]) };
    static PACKETS: RefCell<[Packet;2]> = const { RefCell::new([Packet::EMPTY,Packet::EMPTY]) };
    static SURFACE: RefCell<Surface> = const { RefCell::new(Surface {
        base:0., pending:false,current:0,motion:None,size:[0.;3],overview:false,
    }) };
}

// SAFETY: Unique exports in the isolated Wasm module. The host writes only
// INPUT between calls and reads the returned prefix until the next success.
#[expect(
    unsafe_code,
    reason = "Unique scalar Wasm exports. No host pointers are accepted."
)]
mod abi {
    use super::{INPUT, Packet, SURFACE, View, ptr};

    #[unsafe(no_mangle)]
    pub extern "C" fn commands() -> *mut f64 {
        INPUT.with_borrow_mut(|words| words.as_mut_ptr())
    }
    #[unsafe(no_mangle)]
    pub extern "C" fn begin() -> f64 {
        SURFACE.with_borrow_mut(|s| {
            // Exact integers in JS and Rust. Never recycle a frame's addresses.
            if s.base >= 9_007_199_254_739_968. {
                return 0.;
            }
            let base = s.base + 1024.;
            s.base = base;
            s.pending = true;
            base
        })
    }
    #[unsafe(no_mangle)]
    pub extern "C" fn present(ticket: f64, len: u32, w: f64, h: f64, top: f64) -> *const Packet {
        INPUT.with_borrow(|input| {
            SURFACE.with_borrow_mut(|s| {
                let Some(words) = input.get(..len as usize) else {
                    s.pending = false;
                    return ptr::null();
                };
                s.submit(
                    ticket,
                    words,
                    &View {
                        width: w,
                        height: h,
                        top,
                    },
                )
                .unwrap_or(ptr::null())
            })
        })
    }
}
