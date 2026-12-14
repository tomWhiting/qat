//! Layout only. Keep token spelling, order and source positions. A restart
//! needs the nesting depth and quote state, never a copy of the record.

use super::{Out, Style};
use std::io::{self, Write};

#[derive(Clone, Copy, Default)]
enum Quote {
    #[default]
    Outside,
    Inside,
    Escape,
}

#[derive(Clone, Copy, Default)]
pub struct Layout {
    depth: u64,
    quote: Quote,
    previous: u8,
    separated: bool,
}

enum Before {
    Keep,
    Space,
    Break,
    Hide,
}

impl Layout {
    const fn step(&mut self, byte: u8) -> Before {
        match self.quote {
            Quote::Escape => self.quote = Quote::Inside,
            Quote::Inside => match byte {
                b'"' => self.quote = Quote::Outside,
                b'\\' => self.quote = Quote::Escape,
                _ => (),
            },
            Quote::Outside => {
                if matches!(byte, b' ' | b'\t' | b'\r') {
                    self.separated = true;
                    return Before::Hide;
                }
                let open = matches!(self.previous, b'{' | b'[');
                let close = matches!(byte, b'}' | b']');
                if byte == b'"' {
                    self.quote = Quote::Inside;
                } else if matches!(byte, b'{' | b'[') {
                    self.depth = self.depth.saturating_add(1);
                } else if close {
                    self.depth = self.depth.saturating_sub(1);
                }
                let previous = self.previous;
                self.previous = byte;
                let separated = self.separated;
                self.separated = false;
                return match (open, close, previous) {
                    (true, true, _) => Before::Keep,
                    (true, _, _) | (_, true, _) | (_, _, b',') => Before::Break,
                    (_, _, b':') => Before::Space,
                    // Keep malformed adjacent literals distinct (e.g. 1 2).
                    _ if separated && previous != 0 && !matches!(byte, b',' | b':') => {
                        Before::Space
                    }
                    _ => Before::Keep,
                };
            }
        }
        Before::Keep
    }

    pub(crate) fn advance(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.step(byte);
        }
    }

    pub(super) fn paint(
        &mut self,
        out: &mut Out<impl Write>,
        style: Style,
        bytes: &[u8],
    ) -> io::Result<()> {
        // Cap expansion per byte, including a hostile run of opening
        // brackets. A display piece already starts on a fresh row.
        const SPACES: &[u8] = &[b' '; 24];
        let mut start = 0;
        for (i, &byte) in bytes.iter().enumerate() {
            let depth = self.depth;
            let before = self.step(byte);
            if matches!(before, Before::Keep) {
                continue;
            }
            out.styled(style, &bytes[start..i])?;
            start = i;
            match before {
                Before::Hide => {
                    out.emit(&bytes[i..=i], b"")?;
                    start += 1;
                }
                Before::Break => {
                    if out.sent != 0 || out.len != 0 {
                        out.raw(b"\n")?;
                    }
                    let indent = depth.min(self.depth).min(12);
                    out.raw(&SPACES[..2 * usize::try_from(indent).expect("bounded depth")])?;
                }
                Before::Space if out.sent != 0 || out.len != 0 => out.raw(b" ")?,
                Before::Space | Before::Keep => (),
            }
        }
        out.styled(style, &bytes[start..])
    }
}

#[cfg(test)]
mod tests {
    use super::Layout;
    use crate::out::Out;
    use crate::style::{Depth, Style};

    #[test]
    fn only_the_selected_subtree_changes_after_lexer_clipping() {
        let replay = br#"skip{"k":1,"k":{"k":2.0},"tail":[3]}skip"#;
        let piece = &replay[4..replay.len() - 4];
        let expected = b"{\"k\":1,\"k\":{\n  \"k\": 2.0\n},\"tail\":[3]}";
        assert_eq!(&piece[11..20], br#"{"k":2.0}"#);
        for cut in 0..=replay.len() {
            let mut actual = Vec::new();
            let mut out = Out::terminal(&mut actual, Depth::None);
            out.clip(4, piece.len());
            out.expand(11..20, Layout::default());
            out.track(piece, 11..20);
            for chunk in [&replay[..cut], &replay[cut..]] {
                out.paint(Style::PLAIN, chunk).expect("paint fragment");
            }
            out.flush().expect("write output");
            let span = out.mapped().expect("subtree mapped");
            assert_eq!(actual, expected, "cut {cut}");
            assert_eq!(&actual[span], b"{\n  \"k\": 2.0\n}");
        }
    }

    #[test]
    fn every_token_partition_preserves_spelling_and_maps_the_value() {
        let data = br#" { "x": [ 0 , { "x" : "a\", }" }, [ ] ], "x": 1.00e-5 } "#;
        let expected = br#"{
  "x": [
    0,
    {
      "x": "a\", }"
    },
    []
  ],
  "x": 1.00e-5
}"#;
        let start = data.iter().position(|&b| b == b'1').expect("number");
        for cut in 0..=data.len() {
            let mut actual = Vec::new();
            let mut out = Out::terminal(&mut actual, Depth::None);
            out.layout = Some(Layout::default());
            out.track(data, start..start + 7);
            for chunk in [&data[..cut], &data[cut..]] {
                out.paint(Style::PLAIN, chunk).expect("paint token");
            }
            out.flush().expect("write output");
            let span = out.mapped().expect("number mapped");
            assert_eq!(actual, expected, "cut {cut}");
            assert_eq!(&actual[span], b"1.00e-5");
        }
    }
}
