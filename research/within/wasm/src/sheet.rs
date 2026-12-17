// All positions are UTF-16 offsets, the same units as a native text selection.
// Keep empty lines, including the one after a final newline.
#[derive(Default)]
#[expect(
    clippy::disallowed_types,
    reason = "One owned UTF-16 document and query, with at most one line and hit per unit"
)]
pub struct Sheet {
    pub text: Vec<u16>,
    pub starts: Vec<usize>,
    pub matches: Vec<usize>,
    pub query: Vec<u16>,
}

impl Sheet {
    pub fn index(&mut self) {
        self.starts.clear();
        self.starts.push(0);
        self.starts.extend(
            self.text
                .iter()
                .enumerate()
                .filter_map(|(i, &c)| (c == 10).then_some(i + 1)),
        );
    }

    pub fn line(&self, at: usize) -> usize {
        self.starts.partition_point(|&x| x <= at).saturating_sub(1)
    }

    pub fn end(&self, i: usize) -> usize {
        self.starts
            .get(i + 1)
            .map_or(self.text.len(), |next| next - 1)
    }

    // Literal, non-overlapping matches. Linear even on a page of identical letters.
    pub fn search(&mut self) {
        self.matches.clear();
        let q = &self.query;
        if q.is_empty() {
            return;
        }
        #[expect(
            clippy::disallowed_macros,
            reason = "One prefix length per query unit for linear-time search"
        )]
        let mut prefix = vec![0; q.len()];
        let advance = |mut n: usize, c: u16, table: &[usize]| {
            while n > 0 && q[n] != c {
                n = table[n - 1];
            }
            n + usize::from(q[n] == c)
        };
        for i in 1..q.len() {
            prefix[i] = advance(prefix[i - 1], q[i], &prefix);
        }
        let mut n = 0;
        for (i, &c) in self.text.iter().enumerate() {
            n = advance(n, c, &prefix);
            if n == q.len() {
                self.matches.push(i + 1 - n);
                n = 0;
            }
        }
    }
}

pub const HEIGHT: f32 = 23.0;
pub const PAD: f32 = 12.0;

#[derive(Clone, Copy, Default, Debug)]
pub struct View {
    pub held: usize,
    pub top: f32,
    // Count of rows using the upper pitch, excluding the reading line.
    // Keep this boundary stable when inspecting a different row.
    bend: usize,
    above: f32,
    below: f32,
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    (1.0 - t) * a + t * b
}

impl View {
    // One continuous sheet with two pitches meeting at the working line.
    // Leave the line where it is unless a screen edge would hide an entire side.
    pub fn at(count: usize, held: usize, scroll: f32, height: f32, distance: f32) -> Self {
        let held = held.min(count - 1);
        let above = held as f32;
        let below = (count - held - 1) as f32;
        let space = (height - 2.0 * PAD - HEIGHT).max(1.0);
        let near = PAD + above * HEIGHT - scroll;
        let margin = space * 0.25;
        let far = near.clamp(
            PAD + margin.min(above * HEIGHT),
            PAD + space - margin.min(below * HEIGHT),
        );
        let top = mix(near, far, distance);
        // Geometric interpolation spends as much travel on the last doubling as the first.
        let pitch = |room: f32, rows: f32| {
            let last = if rows == 0. {
                HEIGHT
            } else {
                (room / rows).min(5.0)
            };
            HEIGHT * (last / HEIGHT).powf(distance)
        };
        Self {
            held,
            bend: held,
            top,
            above: pitch(far - PAD, above),
            below: pitch(PAD + space - far, below),
        }
    }

    pub fn y(self, line: usize) -> f32 {
        // Measure each difference before converting to pixels so the
        // two adjacent rows remain distinct even very far down a file.
        let after = line > self.held;
        let row = line - usize::from(after);
        let upper = row.min(self.bend) as isize - self.held.min(self.bend) as isize;
        let lower =
            row.saturating_sub(self.bend) as isize - self.held.saturating_sub(self.bend) as isize;
        self.top
            + if after { HEIGHT } else { 0. }
            + upper as f32 * self.above
            + lower as f32 * self.below
    }

    pub fn hit(self, y: f32, count: usize) -> usize {
        if self.bend != self.held {
            let (mut lo, mut hi) = (0, count);
            while lo + 1 < hi {
                let mid = (lo + hi) / 2;
                if self.y(mid) <= y {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            return lo;
        }
        let at = if y < self.top {
            self.held
                .saturating_sub(((self.top - y) / self.above).ceil() as usize)
        } else if y < self.top + HEIGHT {
            self.held
        } else {
            self.held + 1 + ((y - self.top - HEIGHT) / self.below).floor() as usize
        };
        at.min(count - 1)
    }

    // Pick against the original sheet, even after the inspected row expands.
    // Otherwise that expansion changes what the next pointer event points at.
    pub fn inspect(self, row: usize, height: f32) -> Self {
        if row == self.held {
            return self;
        }
        let mid = (self.y(row) + self.y(row + 1)) * 0.5;
        let top = (mid - HEIGHT / 2.).clamp(0., (height - HEIGHT).max(0.));
        Self {
            held: row,
            top,
            ..self
        }
    }

    // Open at a different place without first rearranging the overview.
    pub fn towards(self, scroll: f32, t: f32) -> Self {
        Self {
            held: self.held,
            bend: self.bend,
            top: mix(self.top, PAD + self.held as f32 * HEIGHT - scroll, t),
            above: mix(self.above, HEIGHT, t),
            below: mix(self.below, HEIGHT, t),
        }
    }
}
