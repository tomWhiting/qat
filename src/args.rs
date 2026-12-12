//! The command line, read one argument at a time without allocating.

use std::ffi::OsStr;

use qat_table::Dialect;

use crate::lang::{self, Lang};

/// When to apply a terminal feature.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum When {
    #[default]
    Auto,
    Always,
    Never,
}

impl When {
    pub const fn parse(value: &[u8]) -> Option<Self> {
        match value {
            b"auto" => Some(Self::Auto),
            b"always" => Some(Self::Always),
            b"never" => Some(Self::Never),
            _ => None,
        }
    }
}

/// The part of an argument that is an option's value: all of it, or what
/// follows `=` or a short flag.
#[cfg_attr(test, derive(Debug, PartialEq, Eq))]
pub struct Value<A> {
    arg: A,
    from: usize,
}

impl<A: AsRef<OsStr>> Value<A> {
    pub fn bytes(&self) -> &[u8] {
        &self.arg.as_ref().as_encoded_bytes()[self.from..]
    }

    /// The value, printable.
    pub fn display(&self) -> std::slice::EscapeAscii<'_> {
        self.bytes().escape_ascii()
    }
}

/// One thing the command line says.
#[cfg_attr(test, derive(Debug, PartialEq, Eq))]
pub enum Arg<A> {
    Help,
    Version,
    ListLanguages,
    Plain,
    Number,
    Paging(When),
    Table(Dialect),
    JsonLines,
    AutoTable(bool),
    BadTable(Value<A>),
    Config(Value<A>),
    NoConfig,
    BadPaging(Value<A>),
    Colour(When),
    /// The language named, if qat knows it.
    Language(Option<&'static Lang>, Value<A>),
    File(A),
    BadColour(Value<A>),
    /// An option that needs a value came last.
    Missing(&'static str),
    Unknown(Value<A>),
}

#[cfg(test)]
impl PartialEq for &'static Lang {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(*self, *other)
    }
}

#[cfg(test)]
impl Eq for &'static Lang {}

#[cfg(test)]
impl std::fmt::Debug for Lang {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name)
    }
}

/// A long option's name.
#[derive(Clone, Copy)]
enum Long {
    Help,
    Version,
    Plain,
    Number,
    Paging,
    Table,
    Config,
    NoConfig,
    ListLanguages,
    Language,
    Colour,
    Unknown,
}

/// Reads arguments as GNU tools do: short flags may cluster, long options
/// take values after `=` or as the next argument, and `--` ends options.
pub struct Parser<I: Iterator> {
    args: I,
    /// A cluster of short flags part read, and where the next one is.
    cluster: Option<(I::Item, usize)>,
    options_done: bool,
}

impl<I> Parser<I>
where
    I: Iterator,
    I::Item: AsRef<OsStr>,
{
    pub const fn new(args: I) -> Self {
        Self {
            args,
            cluster: None,
            options_done: false,
        }
    }

    fn short(&mut self, arg: I::Item, pos: usize) -> Arg<I::Item> {
        let bytes = arg.as_ref().as_encoded_bytes();
        let flag = bytes[pos];
        let more = pos + 1 < bytes.len();
        let simple = match flag {
            b'h' => Arg::Help,
            b'V' => Arg::Version,
            b'L' => Arg::ListLanguages,
            b'p' => Arg::Plain,
            b'n' => Arg::Number,
            b'l' if more => return language(Value { arg, from: pos + 1 }),
            b'l' => return self.value().map_or(Arg::Missing("-l"), language),
            _ => return Arg::Unknown(Value { arg, from: 0 }),
        };
        if more {
            self.cluster = Some((arg, pos + 1));
        }
        simple
    }

    fn long(&mut self, arg: I::Item) -> Arg<I::Item> {
        let bytes = arg.as_ref().as_encoded_bytes();
        let eq = bytes.iter().position(|&b| b == b'=');
        let long = match &bytes[2..eq.unwrap_or(bytes.len())] {
            b"help" => Long::Help,
            b"version" => Long::Version,
            b"plain" => Long::Plain,
            b"number" => Long::Number,
            b"paging" => Long::Paging,
            b"table" => Long::Table,
            b"config" => Long::Config,
            b"no-config" => Long::NoConfig,
            b"list-languages" => Long::ListLanguages,
            b"language" => Long::Language,
            b"color" | b"colour" => Long::Colour,
            _ => Long::Unknown,
        };
        match (long, eq) {
            (Long::Help, None) => Arg::Help,
            (Long::Version, None) => Arg::Version,
            (Long::Plain, None) => Arg::Plain,
            (Long::Number, None) => Arg::Number,
            (Long::Paging, Some(e)) => paging(Value { arg, from: e + 1 }),
            (Long::Paging, None) => self.value().map_or(Arg::Missing("--paging"), paging),
            (Long::Table, Some(e)) => table(Value { arg, from: e + 1 }),
            (Long::Table, None) => self.value().map_or(Arg::Missing("--table"), table),
            (Long::Config, Some(e)) => Arg::Config(Value { arg, from: e + 1 }),
            (Long::Config, None) => self.value().map_or(Arg::Missing("--config"), Arg::Config),
            (Long::NoConfig, None) => Arg::NoConfig,
            (Long::ListLanguages, None) => Arg::ListLanguages,
            (Long::Language, Some(e)) => language(Value { arg, from: e + 1 }),
            (Long::Language, None) => self.value().map_or(Arg::Missing("--language"), language),
            (Long::Colour, Some(e)) => colour(Value { arg, from: e + 1 }),
            (Long::Colour, None) => self.value().map_or(Arg::Missing("--color"), colour),
            _ => Arg::Unknown(Value { arg, from: 0 }),
        }
    }

    /// The next argument, as an option's value.
    fn value(&mut self) -> Option<Value<I::Item>> {
        self.args.next().map(|arg| Value { arg, from: 0 })
    }
}

fn language<A: AsRef<OsStr>>(value: Value<A>) -> Arg<A> {
    Arg::Language(lang::by_name(value.bytes()), value)
}

fn paging<A: AsRef<OsStr>>(value: Value<A>) -> Arg<A> {
    When::parse(value.bytes()).map_or(Arg::BadPaging(value), Arg::Paging)
}

fn table<A: AsRef<OsStr>>(value: Value<A>) -> Arg<A> {
    match value.bytes() {
        b"auto" => Arg::AutoTable(true),
        b"off" => Arg::AutoTable(false),
        b"jsonl" => Arg::JsonLines,
        b"csv" => Arg::Table(Dialect::Csv),
        b"tsv" => Arg::Table(Dialect::Tsv),
        _ => Arg::BadTable(value),
    }
}

fn colour<A: AsRef<OsStr>>(value: Value<A>) -> Arg<A> {
    When::parse(value.bytes()).map_or(Arg::BadColour(value), Arg::Colour)
}

impl<I> Iterator for Parser<I>
where
    I: Iterator,
    I::Item: AsRef<OsStr>,
{
    type Item = Arg<I::Item>;

    fn next(&mut self) -> Option<Self::Item> {
        if let Some((arg, pos)) = self.cluster.take() {
            return Some(self.short(arg, pos));
        }
        let arg = self.args.next()?;
        let bytes = arg.as_ref().as_encoded_bytes();
        if self.options_done || bytes == b"-" || !bytes.starts_with(b"-") {
            return Some(Arg::File(arg));
        }
        if bytes == b"--" {
            self.options_done = true;
            return self.next();
        }
        if bytes.starts_with(b"--") {
            return Some(self.long(arg));
        }
        Some(self.short(arg, 1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&'static str]) -> Vec<Arg<&'static str>> {
        Parser::new(args.iter().copied()).collect()
    }

    fn value(arg: &'static str, from: usize) -> Value<&'static str> {
        Value { arg, from }
    }

    #[test]
    fn files_and_stdin() {
        assert_eq!(
            parse(&["a", "-", "b"]),
            [Arg::File("a"), Arg::File("-"), Arg::File("b")]
        );
    }

    #[test]
    fn double_dash_ends_options() {
        assert_eq!(
            parse(&["-p", "--", "-p", "--"]),
            [Arg::Plain, Arg::File("-p"), Arg::File("--")]
        );
    }

    #[test]
    fn short_flags_cluster() {
        assert_eq!(parse(&["-pV"]), [Arg::Plain, Arg::Version]);
        assert_eq!(parse(&["-hL"]), [Arg::Help, Arg::ListLanguages]);
    }

    #[test]
    fn language_forms() {
        let rust = Some(&lang::RUST);
        assert_eq!(parse(&["-l", "rs"]), [Arg::Language(rust, value("rs", 0))]);
        assert_eq!(
            parse(&["-lrust"]),
            [Arg::Language(rust, value("-lrust", 2))]
        );
        assert_eq!(
            parse(&["-plrust"]),
            [Arg::Plain, Arg::Language(rust, value("-plrust", 3))]
        );
        assert_eq!(
            parse(&["--language=RUST"]),
            [Arg::Language(rust, value("--language=RUST", 11))]
        );
        assert_eq!(
            parse(&["--language", "rust", "f"]),
            [Arg::Language(rust, value("rust", 0)), Arg::File("f")]
        );
        assert_eq!(
            parse(&["-l", "cobol"]),
            [Arg::Language(None, value("cobol", 0))]
        );
        assert_eq!(parse(&["-l"]), [Arg::Missing("-l")]);
        assert_eq!(parse(&["--language"]), [Arg::Missing("--language")]);
    }

    #[test]
    fn colour_forms() {
        assert_eq!(parse(&["--color=never"]), [Arg::Colour(When::Never)]);
        assert_eq!(parse(&["--colour", "always"]), [Arg::Colour(When::Always)]);
        assert_eq!(parse(&["--color", "auto"]), [Arg::Colour(When::Auto)]);
        assert_eq!(
            parse(&["--color=often"]),
            [Arg::BadColour(value("--color=often", 8))]
        );
        assert_eq!(parse(&["--color"]), [Arg::Missing("--color")]);
    }

    #[test]
    fn table_dialects_consume_one_value() {
        assert_eq!(
            parse(&["--table=csv", "a", "--table", "tsv", "--", "--table"]),
            [
                Arg::Table(Dialect::Csv),
                Arg::File("a"),
                Arg::Table(Dialect::Tsv),
                Arg::File("--table"),
            ]
        );
        assert_eq!(parse(&["--table"]), [Arg::Missing("--table")]);
        assert_eq!(
            parse(&["--table=json", "--table", ""]),
            [
                Arg::BadTable(value("--table=json", 8)),
                Arg::BadTable(value("", 0))
            ]
        );
    }

    #[test]
    fn long_flags() {
        assert_eq!(
            parse(&["--help", "--version", "--plain", "--list-languages"]),
            [Arg::Help, Arg::Version, Arg::Plain, Arg::ListLanguages]
        );
    }

    #[test]
    fn unknown_options() {
        assert_eq!(parse(&["-x"]), [Arg::Unknown(value("-x", 0))]);
        assert_eq!(parse(&["--help=me"]), [Arg::Unknown(value("--help=me", 0))]);
    }

    #[test]
    fn values_display_escaped() {
        assert_eq!(
            value("--language=é", 11).display().to_string(),
            "\\xc3\\xa9"
        );
    }
}
