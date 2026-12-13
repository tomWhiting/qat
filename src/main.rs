//! `qat`: `cat`, with colour.
//!
//! Highlight code and render Markdown on terminals. Redirected output is
//! byte-exact by default. Line numbers require explicit opt-in.

#![cfg_attr(verus_only, feature(proc_macro_hygiene))]

#[cfg(verus_only)]
use vstd::prelude::*;

mod args;
mod config;
mod highlight;
mod lang;
mod markdown;
mod out;
#[cfg(any(target_os = "macos", target_os = "linux"))]
mod pager;
mod reader;
mod style;
mod term;

use std::io::{self, IsTerminal, Write};
use std::path::Path;
use std::process::ExitCode;

use args::{Arg, Parser, When};
use lang::Lang;
use out::Out;
use reader::{Numbering, Show};
use style::{Depth, Style, theme};

/// The version, kept equal to Cargo's by a test. Verus builds without Cargo.
const VERSION: &str = "0.1.0";

const HELP: &str = "qat 0.1.0 — cat, with colour

Usage: qat [OPTIONS] [FILE]...

Prints each FILE, or standard input when there is none or it is -, to standard
output. To a terminal, code is highlighted and Markdown is rendered. Anywhere
else, the bytes pass through untouched unless numbering or colour is requested.

Options:
  -l, --language <NAME>  Read input as NAME; see --list-languages
  -n, --number           Number physical lines from 1 in each file, even in a pipe
  -p, --plain            Copy bytes untouched, overriding colour and numbering
      --paging <WHEN>    Native pager: auto, always or never [default: auto]
      --table <MODE>     auto (default), off, csv, tsv or jsonl. Auto uses .csv and .tsv
      --config <FILE>    Read pager settings from FILE
      --no-config        Ignore user settings
      --color <WHEN>     When to use colour: auto, always or never [default: auto]
  -L, --list-languages   List the languages qat knows, and the names that select them
  -h, --help             Print this help
  -V, --version          Print the version

Settings: $XDG_CONFIG_HOME/qat/config or ~/.config/qat/config.
Defaults: paging = auto, toggle_numbers = n, toggle_table = t.
Tables: header_row = on, header_column = on. H and C toggle these pins.
In the pager: n toggles numbers, j/k or arrows move, Space/b page,
g/G go to the start/end, 42g jumps to line 42 and q quits.
In JSONL, p toggles indented records (toggle_pretty = p), t opens the table.
Press f to filter JSONL with a jq expression. Enter applies, empty Enter clears.
In tables, h/l or left/right move by column. Press t to switch to source.
w wraps the selected value (preview_rows = 4), u switches decoded/raw text.
/ and ? search source bytes as you type. Ctrl-R toggles regex in the prompt.
Ctrl-T restricts a literal or regex to comments in code or labelled Markdown fences.
Ctrl-K toggles exact decoded JSON key search (strict JSON or JSON Lines).
From a CSV or TSV table, Ctrl-F in the prompt searches the selected column.
In filtered JSONL each visible record is searched separately.
Ctrl-N and Ctrl-P move between hits.
Enter accepts the preview. Esc restores the starting view.
] and [ find later and earlier matches. Repeat at a boundary to wrap.
Search defaults to literal. Set search_mode = regex to start in regex mode.
Config keys: filter, search_forward, search_backward, next_match, previous_match,
max_query_bytes (default 65536), max_sources (default 16).

Colour is off when NO_COLOR is set, or TERM is dumb. It is 24-bit when
COLORTERM is truecolor or 24bit, and otherwise uses the 256-colour palette.
";

/// What the command line asked for.
#[derive(Default)]
struct Options {
    colour: When,
    settings: config::Settings,
    plain: bool,
    number: bool,
    lang: Option<&'static Lang>,
    table: Option<qat_table::Dialect>,
    json_table: bool,
    files: usize,
}

fn main() -> ExitCode {
    let mut options = Options::default();
    let mut paging = None;
    let mut auto_table = None;
    let mut config_path = None;
    let mut no_config = false;
    let mut stderr = io::stderr().lock();
    for arg in Parser::new(std::env::args_os().skip(1)) {
        return match arg {
            Arg::Help => print(&[HELP.as_bytes()]),
            Arg::Version => print(&[b"qat ", VERSION.as_bytes(), b"\n"]),
            Arg::ListLanguages => list_languages(),
            Arg::Number => {
                options.number = true;
                continue;
            }
            Arg::Plain => {
                options.plain = true;
                continue;
            }
            Arg::Paging(when) => {
                paging = Some(when);
                continue;
            }
            Arg::JsonLines => {
                options.json_table = true;
                options.table = None;
                continue;
            }
            Arg::AutoTable(auto) => {
                options.json_table = false;
                options.table = None;
                auto_table = Some(auto);
                continue;
            }
            Arg::Table(dialect) => {
                options.json_table = false;
                options.table = Some(dialect);
                continue;
            }
            Arg::Config(path) => {
                config_path = Some(path);
                no_config = false;
                continue;
            }
            Arg::NoConfig => {
                no_config = true;
                continue;
            }
            Arg::Colour(when) => {
                options.colour = when;
                continue;
            }
            Arg::Language(Some(lang), _) => {
                options.lang = Some(lang);
                continue;
            }
            Arg::File(_) => {
                options.files += 1;
                continue;
            }
            Arg::Language(None, name) => usage(
                &mut stderr,
                format_args!(
                    "unknown language '{}'; see --list-languages",
                    name.display()
                ),
            ),
            Arg::BadColour(value) => usage(
                &mut stderr,
                format_args!(
                    "--color takes auto, always or never, not '{}'",
                    value.display()
                ),
            ),
            Arg::Missing(flag) => usage(&mut stderr, format_args!("{flag} needs a value")),
            Arg::Unknown(flag) => usage(
                &mut stderr,
                format_args!("unknown option '{}'; see --help", flag.display()),
            ),
            Arg::BadTable(value) => usage(
                &mut stderr,
                format_args!(
                    "--table expected auto, off, csv, tsv or jsonl, got '{}'",
                    value.display()
                ),
            ),
            Arg::BadPaging(value) => usage(
                &mut stderr,
                format_args!(
                    "--paging takes auto, always or never, not '{}'",
                    value.display()
                ),
            ),
        };
    }
    let path = config_path.as_ref().map(args::Value::bytes);
    configured(options, path, no_config, auto_table, paging)
}

fn configured(
    mut options: Options,
    path: Option<&[u8]>,
    no_config: bool,
    auto_table: Option<bool>,
    paging: Option<When>,
) -> ExitCode {
    let mut stderr = io::stderr().lock();
    if !no_config && !options.plain && io::stdout().is_terminal() {
        options.settings = match config::load(path, &mut stderr) {
            Ok(settings) => settings,
            Err(code) => return code,
        };
    }
    options.settings.auto_table = auto_table.unwrap_or(options.settings.auto_table);
    options.settings.paging = paging.unwrap_or(options.settings.paging);
    run(&options, &mut stderr)
}

/// Prints `parts` to standard output.
fn print(parts: &[&[u8]]) -> ExitCode {
    let mut stdout = io::stdout().lock();
    match parts
        .iter()
        .try_for_each(|p| stdout.write_all(p))
        .and_then(|()| stdout.flush())
    {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) if e.kind() == io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}

/// Reports a command-line mistake.
fn usage(stderr: &mut impl Write, message: std::fmt::Arguments<'_>) -> ExitCode {
    // Nothing useful can be done if standard error itself is gone.
    drop(writeln!(stderr, "qat: {message}"));
    ExitCode::from(2)
}

fn list_languages() -> ExitCode {
    let mut out = Out::new(
        io::stdout().lock(),
        colour_depth(When::Auto, io::stdout().is_terminal()),
    );
    let result = lang::ALL.iter().try_for_each(|l| {
        out.paint(theme::KEYWORD, l.name.as_bytes())?;
        for (k, alias) in l.aliases.iter().chain(l.files).enumerate() {
            out.paint(theme::PUNCT, if k == 0 { b"  " } else { b", " })?;
            out.paint(Style::PLAIN, alias.as_bytes())?;
        }
        out.paint(Style::PLAIN, b"\n")
    });
    match result.and_then(|()| out.flush()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) if e.kind() == io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}

/// How much colour to use, given what was asked for and where output goes.
fn colour_depth(when: When, tty: bool) -> Depth {
    let env_allows = || {
        std::env::var_os("NO_COLOR").is_none_or(|v| v.is_empty())
            && std::env::var_os("TERM").is_none_or(|t| t != "dumb")
    };
    let on = match when {
        When::Always => true,
        When::Never => false,
        When::Auto => tty && env_allows(),
    };
    let truecolor = std::env::var_os("COLORTERM").is_some_and(|c| c == "truecolor" || c == "24bit");
    match (on, truecolor) {
        (false, _) => Depth::None,
        (true, true) => Depth::TrueColor,
        (true, false) => Depth::Ansi256,
    }
}

fn run(options: &Options, stderr: &mut impl Write) -> ExitCode {
    let stdout = io::stdout();
    let tty = stdout.is_terminal();
    let depth = if options.plain {
        Depth::None
    } else {
        colour_depth(options.colour, tty)
    };
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    if tty && !options.plain && options.settings.paging != When::Never {
        match pager::run(options, depth) {
            Ok(Some(false)) => return ExitCode::SUCCESS,
            Ok(Some(true)) => return ExitCode::FAILURE,
            Ok(None) => {}
            Err(e) => {
                drop(writeln!(stderr, "qat: {e}"));
                return ExitCode::FAILURE;
            }
        }
    }
    let mut out = if tty && !options.plain {
        Out::terminal(stdout.lock(), depth)
    } else {
        Out::new(stdout.lock(), depth)
    };
    let mut show = Show {
        lang: options.lang,
        tty,
        headers: tty && depth != Depth::None && options.files > 1,
        numbering: if options.number && !options.plain {
            Numbering::Ready
        } else {
            Numbering::Off
        },
    };

    let mut failed = false;
    let stdin_only = [std::ffi::OsStr::new("-")];
    let named = Parser::new(std::env::args_os().skip(1)).filter_map(|a| match a {
        Arg::File(f) => Some(f),
        _ => None,
    });
    let mut each = |name: &std::ffi::OsStr| -> bool {
        match show.file(name, &mut out) {
            Ok(()) => true,
            Err(e) if e.kind() == io::ErrorKind::BrokenPipe => false,
            Err(e) => {
                // Flush what came before, so the error lands after it.
                drop(out.reset().and_then(|()| out.flush()));
                let shown = if name == "-" {
                    Path::new("standard input")
                } else {
                    Path::new(name)
                };
                if io::stderr().is_terminal() {
                    drop(writeln!(
                        stderr,
                        "qat: {}: {e}",
                        shown.as_os_str().as_encoded_bytes().escape_ascii()
                    ));
                } else {
                    drop(writeln!(stderr, "qat: {}: {e}", shown.display()));
                }
                failed = true;
                true
            }
        }
    };
    if options.files == 0 {
        stdin_only.iter().all(|n| each(n));
    } else {
        named.take_while(|n| each(n)).for_each(drop);
    }
    match out.reset().and_then(|()| out.flush()) {
        Err(e) if e.kind() != io::ErrorKind::BrokenPipe => {
            drop(writeln!(stderr, "qat: {e}"));
            ExitCode::FAILURE
        }
        _ if failed => ExitCode::FAILURE,
        _ => ExitCode::SUCCESS,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reader::CHUNK;

    #[test]
    fn version_matches_cargo() {
        assert_eq!(VERSION, env!("CARGO_PKG_VERSION"));
        assert!(HELP.starts_with(&format!("qat {VERSION} ")));
    }

    #[test]
    fn colour_choice() {
        assert_eq!(colour_depth(When::Never, true), Depth::None);
        assert_ne!(colour_depth(When::Always, false), Depth::None);
    }

    fn shown(
        depth: Depth,
        tty: bool,
        lang: Option<&'static Lang>,
        path: Option<&Path>,
        input: &[u8],
    ) -> Vec<u8> {
        let mut out = Box::new(Out::new(Vec::new(), depth));
        let mut show = Show {
            lang,
            tty,
            headers: false,
            numbering: Numbering::Off,
        };
        show.stream(path, &mut &input[..], &mut out)
            .expect("write to memory");
        out.into_inner()
    }

    #[test]
    fn without_colour_bytes_pass_through() {
        let input = b"fn main() {}\n\x1b[31m\0binary";
        assert_eq!(
            shown(Depth::None, true, None, Some(Path::new("a.rs")), input),
            input
        );
    }

    #[test]
    fn binary_is_withheld_from_terminals_only() {
        let input = b"\0\x01\x02";
        let to_tty = shown(Depth::TrueColor, true, None, None, input);
        assert!(!to_tty.contains(&0));
        assert!(to_tty.windows(6).any(|w| w == b"qat -p"));
        assert_eq!(shown(Depth::TrueColor, false, None, None, input), input);
    }

    #[test]
    fn plain_text_is_untouched_even_in_colour() {
        let input = b"just words\n";
        assert_eq!(
            shown(
                Depth::TrueColor,
                true,
                None,
                Some(Path::new("notes.txt")),
                input
            ),
            input
        );
    }

    #[test]
    fn code_is_highlighted_by_path_or_override() {
        let by_path = shown(
            Depth::TrueColor,
            true,
            None,
            Some(Path::new("a.rs")),
            b"fn x",
        );
        assert!(by_path.starts_with(b"\x1b["), "{}", by_path.escape_ascii());
        let forced = shown(
            Depth::TrueColor,
            true,
            Some(&lang::RUST),
            Some(Path::new("a.txt")),
            b"fn x",
        );
        assert_eq!(by_path, forced);
        assert!(by_path.ends_with(b"\x1b[0m"));
    }

    #[test]
    fn markdown_is_rendered() {
        let out = shown(
            Depth::TrueColor,
            true,
            None,
            Some(Path::new("a.md")),
            b"**b**\n",
        );
        assert!(!out.windows(2).any(|w| w == b"**"));
    }

    #[test]
    fn long_input_streams_in_chunks() {
        let input = "let x = 1;\n".repeat(CHUNK / 4);
        let out = shown(
            Depth::TrueColor,
            true,
            None,
            Some(Path::new("a.rs")),
            input.as_bytes(),
        );
        let lines = out.split(|&b| b == b'\n').count() - 1;
        assert_eq!(lines, CHUNK / 4);
    }
}
