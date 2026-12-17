// One piece per instance. Layout, inverse picking and painting use the
// same projected places, and take no time, previous frame or animation state.
mod field;
mod ink;
use field::{Field, View};
use ink::{Canvas, Glyph};
use std::cell::RefCell;

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a * (1. - t) + b * t
}
fn smooth(t: f32) -> f32 {
    t * t * (3. - 2. * t)
}
fn step(value: f32, lo: f32, hi: f32) -> f32 {
    smooth(((value - lo) / (hi - lo)).clamp(0., 1.))
}

struct Work {
    field: Field,
    canvas: Canvas,
    mask: [u8; 256 * 128],
}
thread_local! {
    static WORK:RefCell<Work>=RefCell::new(Work{field:Field::default(),canvas:Canvas::default(),mask:[0;256*128]});
}

// The two pointers refer to module-owned storage. The host fills one
// fixed mask, and consumes the frame before making the next mutating call.
#[unsafe(no_mangle)]
pub extern "C" fn mask() -> *mut u8 {
    WORK.with_borrow_mut(|w| w.mask.as_mut_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn glyph(em: f32, origin: f32, middle: f32, width: f32) -> usize {
    WORK.with_borrow_mut(|w| {
        let i = w.field.glyphs.len();
        w.field
            .glyphs
            .push(Glyph::cut(&w.mask, 256, em, origin, middle, width));
        i
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn reset(atlas: bool) {
    WORK.with_borrow_mut(|w| {
        w.field.clear();
        if atlas {
            w.field.glyphs.clear();
        }
    })
}
#[unsafe(no_mangle)]
pub extern "C" fn place(row: usize, group: usize, source: usize, gap: f32) {
    WORK.with_borrow_mut(|w| w.field.add(row, group, source, gap))
}
#[unsafe(no_mangle)]
pub extern "C" fn letter(id: usize) {
    WORK.with_borrow_mut(|w| w.field.letter(id))
}

#[unsafe(no_mangle)]
pub extern "C" fn draw(
    width: usize,
    height: usize,
    scale: f32,
    z: f32,
    held: usize,
    start: usize,
    end: usize,
) -> *const u32 {
    WORK.with_borrow_mut(|w| {
        let view = View {
            w: width as f32,
            h: height as f32,
            scale,
            z,
            held,
        };
        w.canvas.clear(width, height);
        w.field.selection = start..end;
        w.field.layout(&view);
        w.field.paint(&mut w.canvas, &view);
        w.canvas.pixels.as_ptr()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn pick(x: f32, y: f32) -> usize {
    WORK.with_borrow(|w| w.field.pick(x, y))
}
#[unsafe(no_mangle)]
pub extern "C" fn edge(i: usize, at: usize) -> f32 {
    WORK.with_borrow(|w| w.field.edge(i, at))
}
#[unsafe(no_mangle)]
pub extern "C" fn middle(i: usize) -> f32 {
    WORK.with_borrow(|w| w.field.places[i].pos.y)
}
#[unsafe(no_mangle)]
pub extern "C" fn size(i: usize) -> f32 {
    WORK.with_borrow(|w| w.field.places[i].pos.size)
}

#[unsafe(no_mangle)]
pub extern "C" fn inspect(row: usize, t: f32) {
    WORK.with_borrow_mut(|w| w.field.rows[row].inspect = t);
}

#[cfg(test)]
mod tests;
