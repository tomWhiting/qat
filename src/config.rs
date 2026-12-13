//! One bounded, declarative reader configuration. Never search the input's
//! directory. The CLI bypasses this module entirely for byte copy.

use std::fs::File;
use std::io::{self, Read, Write};
use std::path::Path;
use std::process::ExitCode;

use qat_session::Bindings;

use crate::{args::When, usage};

const LIMIT: usize = 4 * 1024;

const DEFAULT_PREVIEW_ROWS: usize = 4;
const DEFAULT_SOURCES: usize = 16;
const DEFAULT_QUERY_BYTES: usize = 65_536;

#[derive(Clone, Copy, Debug)]
pub struct Detail {
    pub open: bool,
    pub decode: bool,
    pub limit: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SearchMode {
    #[default]
    Literal,
    Regex,
}

#[derive(Debug)]
pub struct Settings {
    pub paging: When,
    pub auto_table: bool,
    pub header_row: bool,
    pub header_column: bool,
    pub detail: Detail,
    pub keys: Bindings,
    /// Mode of a fresh search prompt. Ctrl-R still toggles within one.
    pub search_mode: SearchMode,
    pub max_query_bytes: usize,
    pub max_sources: usize,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            paging: When::default(),
            auto_table: true,
            header_row: true,
            header_column: true,
            detail: Detail {
                open: false,
                decode: true,
                limit: DEFAULT_PREVIEW_ROWS,
            },
            keys: Bindings::default(),
            search_mode: SearchMode::default(),
            max_query_bytes: DEFAULT_QUERY_BYTES,
            max_sources: DEFAULT_SOURCES,
        }
    }
}

pub fn load(explicit: Option<&[u8]>, stderr: &mut impl Write) -> Result<Settings, ExitCode> {
    if let Some(bytes) = explicit {
        #[cfg(unix)]
        let path = <std::ffi::OsStr as std::os::unix::ffi::OsStrExt>::from_bytes(bytes);
        #[cfg(not(unix))]
        let path = std::str::from_utf8(bytes)
            .map_err(|_| usage(stderr, format_args!("invalid --config path")))?;
        return read(Path::new(path), true, stderr);
    }

    let absolute = |name| std::env::var_os(name).filter(|dir| Path::new(dir).is_absolute());
    let path = if let Some(dir) = absolute("XDG_CONFIG_HOME") {
        Path::new(&dir).join("qat/config")
    } else if let Some(home) = absolute("HOME") {
        Path::new(&home).join(".config/qat/config")
    } else {
        return Ok(Settings::default());
    };
    read(&path, false, stderr)
}

fn read(path: &Path, required: bool, stderr: &mut impl Write) -> Result<Settings, ExitCode> {
    let name = path.as_os_str().as_encoded_bytes().escape_ascii();
    let mut report = |e| usage(stderr, format_args!("{name}: {e}"));
    let mut file = match std::fs::metadata(path) {
        Ok(meta) if meta.is_file() => File::open(path).map_err(report)?,
        Ok(_) => {
            return Err(usage(
                stderr,
                format_args!("{name}: expected a regular file"),
            ));
        }
        Err(e) if !required && e.kind() == io::ErrorKind::NotFound => {
            return Ok(Settings::default());
        }
        Err(e) => return Err(report(e)),
    };
    let mut buf = [0; LIMIT + 1];
    let mut len = 0;
    loop {
        match file.read(&mut buf[len..]) {
            Ok(0) => break,
            Ok(n) => len += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(usage(stderr, format_args!("{name}: {e}"))),
        }
        if len > LIMIT {
            return Err(usage(
                stderr,
                format_args!("{name}: configuration exceeds {LIMIT} bytes"),
            ));
        }
    }
    parse(&buf[..len]).map_err(|(line, key, reason)| {
        usage(
            stderr,
            format_args!("{name}:{line}: {}: {reason}", key.escape_ascii()),
        )
    })
}

type Issue<'a> = (usize, &'a [u8], &'static str);

const SHORTCUTS: [&[u8]; 12] = [
    b"toggle_numbers",
    b"search_forward",
    b"search_backward",
    b"next_match",
    b"previous_match",
    b"toggle_table",
    b"toggle_pretty",
    b"toggle_wrap",
    b"toggle_decode",
    b"toggle_header_row",
    b"toggle_header_column",
    b"filter",
];

fn default_keys() -> [u8; SHORTCUTS.len()] {
    let Bindings {
        toggle,
        forward,
        backward,
        next,
        previous,
        table,
        pretty,
        wrap,
        decode,
        header_row,
        header_column,
        filter,
    } = Bindings::default();
    [
        toggle,
        forward,
        backward,
        next,
        previous,
        table,
        pretty,
        wrap,
        decode,
        header_row,
        header_column,
        filter,
    ]
}

const fn bindings(keys: [u8; SHORTCUTS.len()]) -> Bindings {
    let [
        toggle,
        forward,
        backward,
        next,
        previous,
        table,
        pretty,
        wrap,
        decode,
        header_row,
        header_column,
        filter,
    ] = keys;
    Bindings {
        toggle,
        forward,
        backward,
        next,
        previous,
        table,
        pretty,
        wrap,
        decode,
        header_row,
        header_column,
        filter,
    }
}

fn bind(
    keys: &mut [u8; SHORTCUTS.len()],
    assigned: &mut [bool; SHORTCUTS.len()],
    key: &[u8],
    value: &[u8],
) -> Result<(), &'static str> {
    let slot = SHORTCUTS
        .iter()
        .position(|&name| name == key)
        .ok_or("unknown setting")?;
    if assigned[slot] {
        return Err("duplicate setting");
    }
    let [byte] = value else {
        return Err("expected one printable ASCII key");
    };
    if !Bindings::can_bind(*byte) {
        return Err("expected an unbound printable ASCII key");
    }
    if let Some(other) = keys.iter().position(|k| k == byte) {
        if assigned[other] {
            return Err("key already assigned to another action");
        }
        // An explicit shortcut can displace an implicit default.
        // Give that action the vacated key, keeping it reachable.
        keys.swap(slot, other);
    } else {
        keys[slot] = *byte;
    }
    assigned[slot] = true;
    Ok(())
}

fn parse(bytes: &[u8]) -> Result<Settings, Issue<'_>> {
    let mut paging = None;
    let mut auto_table = None;
    let mut wrap = None;
    let mut decode = None;
    let mut preview = None;
    let mut pin_row = None;
    let mut pin_column = None;
    let mut limit = None;
    let mut sources = None;
    let mut search = None;
    let mut keys = default_keys();
    let mut assigned = [false; SHORTCUTS.len()];
    for (index, raw) in bytes.split(|&b| b == b'\n').enumerate() {
        let line = raw.trim_ascii();
        if line.is_empty() || line.starts_with(b"#") {
            continue;
        }
        let Some(eq) = line.iter().position(|&b| b == b'=') else {
            return Err((index + 1, line, "expected key = value"));
        };
        let key = line[..eq].trim_ascii();
        let value = line[eq + 1..].trim_ascii();
        let error = |reason| (index + 1, key, reason);
        match key {
            b"paging" if paging.is_none() => {
                paging = Some(
                    When::parse(value).ok_or_else(|| error("expected auto, always or never"))?,
                );
            }
            b"table" | b"header_row" | b"header_column" | b"table_wrap" | b"table_decode" => {
                let slot = match key {
                    b"table" => &mut auto_table,
                    b"table_wrap" => &mut wrap,
                    b"table_decode" => &mut decode,
                    b"header_row" => &mut pin_row,
                    _ => &mut pin_column,
                };
                if slot.is_some() {
                    return Err(error("duplicate setting"));
                }
                *slot = Some(match (key, value) {
                    (_, b"off") => false,
                    (b"table", b"auto") => true,
                    (b"table", _) => return Err(error("expected auto or off")),
                    (_, b"on") => true,
                    _ => return Err(error("expected on or off")),
                });
            }
            b"max_query_bytes" | b"max_sources" | b"preview_rows" => {
                let slot = match key {
                    b"preview_rows" => &mut preview,
                    b"max_sources" => &mut sources,
                    _ => &mut limit,
                };
                if slot.is_some() {
                    return Err(error("duplicate setting"));
                }
                *slot = Some(
                    std::str::from_utf8(value)
                        .ok()
                        .filter(|_| value.iter().all(u8::is_ascii_digit))
                        .and_then(|s| s.parse::<usize>().ok())
                        .filter(|&n| n > 0)
                        .ok_or_else(|| error("expected a positive decimal count"))?,
                );
            }
            b"search_mode" => {
                if search.is_some() {
                    return Err(error("duplicate setting"));
                }
                search = Some(match value {
                    b"literal" => SearchMode::Literal,
                    b"regex" => SearchMode::Regex,
                    _ => return Err(error("expected literal or regex")),
                });
            }
            b"paging" => return Err(error("duplicate setting")),
            _ => {
                bind(&mut keys, &mut assigned, key, value).map_err(error)?;
            }
        }
    }
    Ok(Settings {
        paging: paging.unwrap_or_default(),
        auto_table: auto_table.unwrap_or(true),
        header_row: pin_row.unwrap_or(true),
        header_column: pin_column.unwrap_or(true),
        detail: Detail {
            open: wrap.unwrap_or(false),
            decode: decode.unwrap_or(true),
            limit: preview.unwrap_or(DEFAULT_PREVIEW_ROWS),
        },
        keys: bindings(keys),
        search_mode: search.unwrap_or_default(),
        max_query_bytes: limit.unwrap_or(DEFAULT_QUERY_BYTES),
        max_sources: sources.unwrap_or(DEFAULT_SOURCES),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn implicit_defaults_and_explicit_swaps_keep_all_actions_reachable() {
        let defaults = parse(b"").expect("empty config");
        assert_eq!(defaults.keys, Bindings::default());
        assert_eq!(defaults.max_query_bytes, 65_536);
        let expected = Bindings {
            toggle: b'/',
            forward: b'n',
            ..Bindings::default()
        };
        for config in [
            "toggle_numbers=/",
            "toggle_numbers=/\nsearch_forward=n",
            "search_forward=n\ntoggle_numbers=/",
        ] {
            assert_eq!(parse(config.as_bytes()).expect("valid swap").keys, expected);
        }
    }

    #[test]
    fn overlapping_defaults_are_resolved_independently_of_assignment_order() {
        let expected = Bindings {
            toggle: b'/',
            forward: b'?',
            backward: b'n',
            next: b'[',
            previous: b']',
            table: b't',
            ..Bindings::default()
        };
        for config in [
            "toggle_numbers=/\nsearch_forward=?\nnext_match=[\nprevious_match=]",
            "previous_match=]\nnext_match=[\nsearch_forward=?\ntoggle_numbers=/",
        ] {
            assert_eq!(
                parse(config.as_bytes()).expect("valid cycle").keys,
                expected
            );
        }
    }

    #[test]
    fn table_toggle_preserves_existing_configured_keys() {
        let expected = Bindings {
            toggle: b't',
            table: b'n',
            ..Bindings::default()
        };
        for config in [
            "toggle_numbers=t",
            "toggle_numbers=t\ntoggle_table=n",
            "toggle_table=n\ntoggle_numbers=t",
        ] {
            assert_eq!(parse(config.as_bytes()).expect("valid swap").keys, expected);
        }
        let keys = parse(b"search_forward=t\ntoggle_table=h\nnext_match=l")
            .expect("valid custom table binding")
            .keys;
        assert_eq!((keys.forward, keys.table, keys.next), (b't', b'h', b'l'));
    }

    #[test]
    fn explicit_bindings_never_displace_each_other() {
        for &setting in &SHORTCUTS {
            let name = std::str::from_utf8(setting).expect("ASCII setting name");
            let duplicate = format!("{name}=a\n# comment\n{name}=z");
            assert_eq!(
                parse(duplicate.as_bytes()).expect_err("duplicate"),
                (3, setting, "duplicate setting")
            );
            for &other in &SHORTCUTS {
                if setting == other {
                    continue;
                }
                let first = std::str::from_utf8(other).expect("ASCII setting name");
                let conflict = format!("{first}=x\n\n{name}=x");
                assert_eq!(
                    parse(conflict.as_bytes()).expect_err("explicit collision"),
                    (3, setting, "key already assigned to another action"),
                );
            }
        }
    }

    #[test]
    fn custom_keys_and_query_limit() {
        let config = b"toggle_numbers=t\nsearch_forward=f\nsearch_backward=F\nnext_match=>\nprevious_match=<\nmax_query_bytes=123";
        let settings = parse(config).expect("valid settings");
        assert_eq!(
            settings.keys,
            Bindings {
                toggle: b't',
                forward: b'f',
                backward: b'F',
                next: b'>',
                previous: b'<',
                table: b'n',
                filter: b'/',
                ..Bindings::default()
            }
        );
        assert_eq!(settings.max_query_bytes, 123);
        assert_eq!(
            parse(b"max_query_bytes=1")
                .expect("one byte")
                .max_query_bytes,
            1
        );
        assert_eq!(
            parse(b"max_query_bytes=70000")
                .expect("larger budget")
                .max_query_bytes,
            70_000
        );
        for value in [
            "",
            "0",
            "-1",
            "+2",
            "1.2",
            "1_000",
            "0x80",
            "12KiB",
            "18446744073709551616",
        ] {
            let input = format!("paging=auto\nmax_query_bytes={value}");
            let (line, name, _) = parse(input.as_bytes()).expect_err("invalid count");
            assert_eq!((line, name), (2, b"max_query_bytes".as_slice()));
        }
    }

    #[test]
    fn configurations_that_already_take_f_still_load() {
        let defaults = default_keys();
        let filter = SHORTCUTS.len() - 1;
        assert_eq!(SHORTCUTS[filter], b"filter");
        assert_eq!(defaults[filter], b'f');
        for (slot, &setting) in SHORTCUTS[..filter].iter().enumerate() {
            let name = std::str::from_utf8(setting).expect("ASCII setting name");
            let vacated = char::from(defaults[slot]);
            let mut expected = defaults;
            expected[slot] = b'f';
            expected[filter] = defaults[slot];
            for config in [
                format!("{name}=f"),
                format!("{name}=f\nfilter={vacated}"),
                format!("filter={vacated}\n{name}=f"),
            ] {
                let keys = parse(config.as_bytes()).expect("valid swap").keys;
                assert_eq!(keys, bindings(expected), "{config}");
            }
        }
        assert_eq!(
            parse(b"filter=f\nsearch_forward=f").expect_err("explicit collision"),
            (
                2,
                b"search_forward".as_slice(),
                "key already assigned to another action"
            ),
        );
    }

    #[test]
    fn search_mode_sets_only_the_fresh_prompt_default() {
        assert_eq!(Settings::default().search_mode, SearchMode::Literal);
        assert_eq!(
            parse(b"").expect("empty config").search_mode,
            SearchMode::Literal
        );
        assert_eq!(
            parse(b" search_mode = regex ").expect("regex").search_mode,
            SearchMode::Regex
        );
        assert_eq!(
            parse(b"search_mode=literal").expect("literal").search_mode,
            SearchMode::Literal
        );
        let keys = parse(b"search_mode=regex").expect("regex").keys;
        assert_eq!(keys, Bindings::default());
        for bad in [
            "search_mode=Regex",
            "search_mode=re",
            "search_mode=",
            "search_mode=regex\nsearch_mode=literal",
        ] {
            let (line, key, _) = parse(bad.as_bytes()).expect_err("invalid mode");
            assert_eq!(
                (line, key),
                (bad.lines().count(), b"search_mode".as_slice())
            );
        }
    }

    #[test]
    fn comments_and_literal_hash() {
        let settings = parse(b" # test\r\npaging=never\r\n toggle_numbers = # ").expect("valid");
        assert_eq!(settings.paging, When::Never);
        assert_eq!(settings.keys.toggle, b'#');
    }

    #[test]
    fn bad_settings_report_the_offending_line() {
        for bad in [
            "paging = yes",
            "header_column=yes",
            "header_row=auto",
            "header_row=off\nheader_row=on",
            "table=on",
            "table_wrap=yes",
            "table_decode=on\ntable_decode=off",
            "preview_rows=0",
            "preview_rows=2\npreview_rows=3",
            "table=auto\ntable=off",
            "missing",
            "foo = x",
            "toggle_numbers=q",
            "search_forward=Q",
            "search_backward=k",
            "previous_match=1",
            "next_match= ",
            "next_match=é",
            "max_query_bytes=1\nmax_query_bytes=2",
            "toggle_numbers=0",
            "toggle_numbers=gg",
            "toggle_numbers=\x1b",
            "paging=auto\npaging=never",
            "toggle_numbers=x\ntoggle_numbers=y",
            "filter=q",
            "filter=7",
            "filter=f\nfilter=f",
            "search_mode=on",
        ] {
            let issue = parse(bad.as_bytes()).expect_err("invalid");
            assert_eq!(issue.0, bad.lines().count());
        }
    }
}
