//! A small, bounded Wasm interface to the same lexer as the terminal.
//! Input is a language name followed by UTF-8. Each output pair holds
//! an exclusive byte end and a class. Zero pairs means use plain text.
use roost_markup::syntax::{
    highlight::{Highlighter, Tokens},
    lang,
    style::{Style, theme},
};
use std::cell::RefCell;
use std::io;

const CAP: usize = 64 * 1024;
const MAX_RUNS: usize = 4096;
struct Runs {
    pairs: [[u32; 2]; MAX_RUNS],
    n: usize,
    end: u32,
}

impl Tokens for Runs {
    fn paint(&mut self, style: Style, bytes: &[u8]) -> io::Result<()> {
        if bytes.is_empty() {
            return Ok(());
        }
        let kind = match style {
            theme::KEYWORD => 1,
            theme::FUNCTION | theme::MACRO => 2,
            theme::STRING | theme::ESCAPE => 3,
            theme::NUMBER => 4,
            theme::COMMENT => 5,
            theme::TYPE | theme::KEY => 6,
            theme::VARIABLE | theme::ATTRIBUTE | theme::LIFETIME => 7,
            _ => 0,
        };
        self.end += bytes.len() as u32;
        if self.n == 0 || self.pairs[self.n - 1][1] != kind {
            if self.n == MAX_RUNS {
                return Err(io::ErrorKind::OutOfMemory.into());
            }
            self.n += 1;
        }
        self.pairs[self.n - 1] = [self.end, kind];
        Ok(())
    }
}

thread_local! {
    static INPUT: RefCell<[u8; CAP]> = const { RefCell::new([0; CAP]) };
    static OUTPUT: RefCell<Runs> = const { RefCell::new(Runs { pairs: [[0; 2]; MAX_RUNS], n: 0, end: 0 }) };
}

#[unsafe(no_mangle)]
pub extern "C" fn input() -> *mut u8 {
    INPUT.with_borrow_mut(|input| input.as_mut_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn output() -> *const u32 {
    OUTPUT.with_borrow(|out| out.pairs.as_ptr().cast())
}

#[unsafe(no_mangle)]
pub extern "C" fn lex(prefix: usize, size: usize) -> usize {
    if size > CAP || prefix > size || prefix > 64 {
        return 0;
    }
    INPUT.with_borrow(|bytes| {
        let Some(language) = lang::by_name(&bytes[..prefix]) else {
            return 0;
        };
        let source = &bytes[prefix..size];
        let mut lexer = Highlighter::new(language);
        OUTPUT.with_borrow_mut(|out| {
            out.n = 0;
            out.end = 0;
            for line in source.split_inclusive(|b| *b == b'\n') {
                let result = match line.strip_suffix(b"\n") {
                    None => lexer.line(line, out),
                    Some(body) => lexer
                        .line(body, out)
                        .and_then(|_| out.paint(Style::PLAIN, b"\n")),
                };
                if result.is_err() {
                    return 0;
                }
            }
            if out.end as usize != source.len() {
                return 0;
            }
            out.n
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn limits_and_unicode() {
        let sample = "rustlet résumé = 3;\n// 🌲";
        INPUT.with_borrow_mut(|b| b[..sample.len()].copy_from_slice(sample.as_bytes()));
        assert!(lex(4, sample.len()) > 3);
        OUTPUT.with_borrow(|out| {
            assert_eq!(out.pairs[0], [3, 1]);
            assert_eq!(out.pairs[out.n - 1], [(sample.len() - 4) as u32, 5]);
        });
        assert_eq!(lex(5, 4), 0);
        assert_eq!(lex(4, CAP + 1), 0);
        INPUT.with_borrow_mut(|b| {
            for chunk in b[4..].as_chunks_mut::<2>().0 {
                chunk.copy_from_slice(b"1 ");
            }
        });
        assert_eq!(lex(4, CAP), 0);
    }
}
