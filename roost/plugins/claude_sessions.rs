//! Saved Claude metadata only. Listing never creates a CLI or touches a worker.
use lodestone_json::Value;
use roost_plugins::json::{Json, decode, quote};
use std::{
    env,
    fmt::Write as _,
    fs::{self, File},
    io::{self, Read},
    os::unix::fs::{FileExt, MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

const WINDOW: usize = 64 << 10;
const PAGE: usize = 30;
const SAMPLE: usize = 256;

fn uuid(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(i, b)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        })
}

fn regular(path: &Path) -> Option<File> {
    let before = path.symlink_metadata().ok()?;
    if !before.is_file() || before.nlink() != 1 {
        return None;
    }
    let mut options = File::options();
    options.read(true);
    // O_NOFOLLOW | O_NONBLOCK. A replaced leaf must not block on a pipe.
    #[cfg(target_os = "macos")]
    options.custom_flags(0x100 | 0x4);
    #[cfg(target_os = "linux")]
    options.custom_flags(0o400000 | 0o4000);
    let file = options.open(path).ok()?;
    let after = file.metadata().ok()?;
    (after.is_file() && after.dev() == before.dev() && after.ino() == before.ino()).then_some(file)
}

#[derive(Default)]
#[expect(
    clippy::disallowed_types,
    reason = "metadata from at most two 64 KiB windows of one transcript"
)]
struct Metadata {
    title: String,
    ai: String,
    summary: String,
    last: String,
    preview: String,
    cwd: String,
    message: bool,
}

#[expect(
    clippy::disallowed_types,
    reason = "one decoded prompt in a bounded metadata window"
)]
fn first(row: Value<'_>) -> String {
    let Some(content) = row.get("message").and_then(|m| m.get("content")) else {
        return String::new();
    };
    if content.raw()[0] == b'"' {
        return decode(content);
    }
    let mut text = String::new();
    for block in content.children().map(|c| c.value) {
        match block.text("type").as_str() {
            "tool_result" => return String::new(),
            "text" if text.is_empty() => text = block.text("text"),
            _ => {}
        }
    }
    text
}

#[expect(
    clippy::disallowed_types,
    reason = "one metadata sample and a 4 KiB sidecar"
)]
impl Metadata {
    fn rows(&mut self, bytes: &[u8], id: &str) -> Option<()> {
        for line in bytes.split(|&b| b == b'\n') {
            let Ok(row) = Value::parse(line) else {
                continue;
            };
            if row.get("isSidechain").is_some_and(|v| v.raw() == b"true")
                || row.get("sessionId").is_some_and(|v| !v.equals_str(id))
            {
                return None;
            }
            if self.cwd.is_empty() {
                self.cwd = row.text("cwd");
            }
            match row.text("type").as_str() {
                "user" | "assistant" => {
                    self.message = true;
                    if self.preview.is_empty()
                        && row.get("type").is_some_and(|v| v.equals_str("user"))
                        && !["isMeta", "isCompactSummary"]
                            .iter()
                            .any(|k| row.get(k).is_some_and(|v| v.raw() == b"true"))
                    {
                        self.preview = first(row);
                    }
                }
                "custom-title" => self.title = row.text("customTitle"),
                "ai-title" => self.ai = row.text("aiTitle"),
                "last-prompt" => self.last = row.text("lastPrompt"),
                "summary" => self.summary = row.text("summary"),
                "relocated" => self.cwd = row.text("relocatedCwd"),
                _ => {}
            }
        }
        Some(())
    }

    fn sample(path: &Path, id: &str, buf: &mut [u8]) -> Option<Self> {
        let file = regular(path)?;
        let len = file.metadata().ok()?.len();
        let mut m = Self::default();
        if len <= buf.len() as u64 {
            file.read_exact_at(&mut buf[..len as usize], 0).ok()?;
            m.rows(&buf[..len as usize], id)?;
        } else {
            let (head, tail) = buf.split_at_mut(WINDOW);
            file.read_exact_at(head, 0).ok()?;
            file.read_exact_at(tail, len - WINDOW as u64).ok()?;
            if let Some(end) = head.iter().rposition(|&b| b == b'\n') {
                m.rows(&head[..end], id)?;
            }
            if let Some(start) = tail.iter().position(|&b| b == b'\n') {
                m.rows(&tail[start + 1..], id)?;
            }
        }
        if !m.message {
            return None;
        }
        let side = path.with_extension("");
        if m.title.is_empty()
            && side.symlink_metadata().is_ok_and(|s| s.is_dir())
            && let Some(file) = regular(&side.join("custom-title.json"))
        {
            let mut bytes = String::new();
            if file.take(4096).read_to_string(&mut bytes).is_ok()
                && let Ok(data) = Value::parse(bytes.as_bytes())
            {
                m.title = data.text("customTitle");
            }
        }
        for fallback in [&mut m.ai, &mut m.last, &mut m.summary] {
            if m.title.is_empty() {
                m.title = std::mem::take(fallback);
            }
        }
        Some(m)
    }
}

#[expect(
    clippy::disallowed_types,
    reason = "up to 65536 candidate IDs and 4096 directory paths"
)]
struct Index {
    dirs: Vec<PathBuf>,
    files: Vec<(u128, String, usize)>,
}

// The CLI replaces each non-alphanumeric UTF-16 code unit. Long keys
// have a hashed suffix. Always check the transcript cwd for collisions.
#[expect(clippy::disallowed_types, reason = "one encoded working directory")]
fn project_key(path: &str) -> String {
    path.encode_utf16()
        .map(|unit| {
            let c = char::from_u32(u32::from(unit)).unwrap_or('-');
            if c.is_ascii_alphanumeric() { c } else { '-' }
        })
        .collect()
}
fn project_matches(key: &str, name: &str) -> bool {
    name == key
        || (key.len() > 200
            && name
                .strip_prefix(&key[..200])
                .is_some_and(|suffix| suffix.starts_with('-')))
        || (key.len() > 143
            && name.len() == 143
            && name.strip_prefix(&key[..126]).is_some_and(|s| {
                s.starts_with('-') && s[1..].bytes().all(|b| b.is_ascii_hexdigit())
            }))
}

impl Index {
    #[expect(
        clippy::disallowed_types,
        reason = "filename and directory metadata only, at most 131072 directory entries"
    )]
    fn read(root: &Path, project: Option<&str>) -> io::Result<Self> {
        let mut out = Self {
            dirs: Vec::new(),
            files: Vec::new(),
        };
        let mut budget = 131072usize;
        let mut count = || {
            budget = budget
                .checked_sub(1)
                .ok_or(io::Error::other("Claude directory entry limit reached"))?;
            Ok::<_, io::Error>(())
        };
        match root.symlink_metadata() {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(out),
            Ok(m) if m.is_dir() => {}
            _ => {
                return Err(io::Error::other(
                    "Claude projects must be a local directory",
                ));
            }
        }
        for dir in fs::read_dir(root)? {
            count()?;
            let dir = dir?;
            if let Some(key) = project
                && !dir
                    .file_name()
                    .to_str()
                    .is_some_and(|name| project_matches(key, name))
            {
                continue;
            }
            if !dir.file_type()?.is_dir() {
                continue;
            }
            if out.dirs.len() == 4096 {
                return Err(io::Error::other("Claude project limit reached"));
            }
            let path = dir.path();
            for entry in fs::read_dir(&path)? {
                count()?;
                let entry = entry?;
                let leaf = entry.file_name();
                let Some(id) = leaf
                    .to_str()
                    .and_then(|s| s.strip_suffix(".jsonl"))
                    .filter(|s| uuid(s))
                else {
                    continue;
                };
                let Ok(meta) = entry.metadata() else { continue };
                if !meta.is_file() || meta.len() == 0 {
                    continue;
                }
                let stamp = meta
                    .modified()?
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_nanos();
                if out.files.len() == 65536 {
                    return Err(io::Error::other("Claude session limit reached"));
                }
                out.files.push((stamp, String::from(id), out.dirs.len()));
            }
            out.dirs.push(path);
        }
        out.files.sort_unstable_by(|a, b| b.cmp(a));
        Ok(out)
    }
}

#[expect(clippy::disallowed_types, reason = "one clipped terminal-safe field")]
fn label(s: &str, n: usize) -> String {
    quote(
        &s.chars()
            .take(n)
            .map(|c| {
                if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') {
                    ' '
                } else {
                    c
                }
            })
            .collect::<String>(),
    )
}

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "bounded index, one reusable 128 KiB buffer and one page of at most 30 rows"
)]
fn page(root: &Path, here: &Path, arg: &str) -> Result<String, String> {
    let mut fields = arg.splitn(3, '\t');
    let all = match fields.next() {
        Some("all") => true,
        Some("here") => false,
        _ => return Err("Expected all or here".into()),
    };
    let cursor = fields.next().ok_or("Missing Claude cursor")?;
    let query = fields
        .next()
        .filter(|s| s.len() <= 4096)
        .ok_or("Invalid Claude query")?;
    let before = if cursor.is_empty() {
        None
    } else {
        let (stamp, id) = cursor
            .split_once(':')
            .filter(|(t, id)| t.len() <= 39 && uuid(id))
            .ok_or("Invalid Claude cursor")?;
        Some((
            stamp.parse::<u128>().map_err(|_| "Invalid Claude cursor")?,
            id,
        ))
    };
    let project = if all {
        None
    } else {
        Some(project_key(
            here.to_str().ok_or("Invalid working directory")?,
        ))
    };
    let index = Index::read(root, project.as_deref())
        .map_err(|e| format!("Cannot list Claude sessions: {e}"))?;
    let mut out = format!(
        r#"{{"provider":"claude","all":{all},"query":{},"rows":["#,
        quote(query)
    );
    let mut buf = vec![0; WINDOW * 2];
    let needle = query.to_lowercase();
    let mut rows = 0;
    let mut next = String::new();
    let eligible = index
        .files
        .iter()
        .filter(|(t, id, _)| before.is_none_or(|b| (*t, id.as_str()) < b));
    let mut files = eligible.peekable();
    for _ in 0..SAMPLE {
        let Some((stamp, id, dir)) = files.next() else {
            break;
        };
        if files.peek().is_some() {
            next = format!("{stamp}:{id}");
        } else {
            next.clear();
        }
        let path = index.dirs[*dir].join(format!("{id}.jsonl"));
        let Some(m) = Metadata::sample(&path, id, &mut buf) else {
            continue;
        };
        if !all && Path::new(&m.cwd) != here {
            continue;
        }
        if !needle.is_empty()
            && ![&m.title, &m.preview]
                .iter()
                .any(|s| s.to_lowercase().contains(&needle))
        {
            continue;
        }
        if rows > 0 {
            out.push(',');
        }
        let _ = write!(
            out,
            r#"{{"id":"{id}","source":"claude","name":{},"preview":{},"cwd":{},"updated":{}}}"#,
            label(&m.title, 128),
            label(&m.preview, 192),
            label(&m.cwd, 4096),
            stamp / 1_000_000_000
        );
        rows += 1;
        if rows == PAGE {
            break;
        }
    }
    let _ = write!(out, r#"],"next":{}}}"#, quote(&next));
    Ok(out)
}

#[expect(
    clippy::disallowed_types,
    reason = "configured Claude data root and one bounded page"
)]
pub(super) fn list(arg: &str) -> Result<String, String> {
    let root = env::var_os("CLAUDE_CONFIG_DIR")
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|h| Path::new(&h).join(".claude")))
        .ok_or("Set HOME or CLAUDE_CONFIG_DIR")?;
    let here = env::current_dir().map_err(|_| "Cannot resolve project directory")?;
    page(&root.join("projects"), &here, arg)
}

#[cfg(test)]
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "synthetic transcript fixtures in this checkout's target directory"
)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;
    use std::time::Duration;
    struct Fixture(PathBuf);
    impl Fixture {
        fn new(label: &str) -> Self {
            let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../target")
                .join(format!("sessions-{label}-{}", std::process::id()));
            fs::create_dir(&dir).unwrap();
            fs::create_dir(dir.join("-test")).unwrap();
            Self(dir)
        }
        fn file(&self, n: usize) -> PathBuf {
            self.0
                .join("-test")
                .join(format!("00000000-0000-0000-0000-{n:012}.jsonl"))
        }
        fn query(&self, arg: &str) -> String {
            page(&self.0, Path::new("/test"), arg).unwrap()
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }

    #[test]
    fn project_keys_and_directories_are_scoped_before_sampling() {
        assert_eq!(project_key("/a/B-c_3/🪶"), "-a-B-c-3---");
        let long = project_key(&"/a".repeat(120));
        assert!(project_matches(&long, &format!("{}-abc123", &long[..200])));
        assert!(!project_matches(&long, "-irrelevant"));
        let f = Fixture::new("scope");
        fs::write(
            f.file(1),
            r#"{"type":"user","cwd":"/test","message":{"content":"correct"}}"#,
        )
        .unwrap();
        fs::create_dir(f.0.join("-other")).unwrap();
        let copy =
            f.0.join("-other/00000000-0000-0000-0000-000000000005.jsonl");
        fs::write(
            copy,
            r#"{"type":"user","cwd":"/test","message":{"content":"wrong project"}}"#,
        )
        .unwrap();
        assert!(f.query("here\t\t").contains("correct"));
        assert!(!f.query("here\t\t").contains("wrong project"));
        assert!(f.query("all\t\t").contains("wrong project"));
    }

    #[test]
    fn bounded_windows_skip_invalid_or_unrelated_sources() {
        let f = Fixture::new("windows");
        let file = f.file(1);
        fs::write(&file,concat!(
            "{\"type\":\"user\",\"cwd\":\"/test\",\"isMeta\":true,\"message\":{\"content\":\"skip me\"}}\n",
            "{\"type\":\"user\",\"message\":{\"content\":[{\"type\":\"tool_result\"}]}}\n",
            "{\"type\":\"user\",\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"useful\\npreview\"}]}}\n"
        )).unwrap();
        File::options()
            .write(true)
            .open(&file)
            .unwrap()
            .write_all_at(
                b"\n{\"type\":\"custom-title\",\"customTitle\":\"Plan \\u001bA\"}\n",
                1 << 30,
            )
            .unwrap();
        fs::write(
            f.file(2),
            r#"{"type":"assistant","sessionId":"wrong","cwd":"/test"}"#,
        )
        .unwrap();
        fs::write(
            f.file(3),
            r#"{"type":"user","isSidechain":true,"cwd":"/test"}"#,
        )
        .unwrap();
        symlink(&file, f.file(4)).unwrap();
        fs::write(
            f.file(5),
            r#"{"type":"user","cwd":"/other","message":{"content":"other prompt"}}"#,
        )
        .unwrap();
        let side = f.file(5).with_extension("");
        fs::create_dir(&side).unwrap();
        fs::write(
            side.join("custom-title.json"),
            r#"{"customTitle":"Other project"}"#,
        )
        .unwrap();
        let actual = f.query("here\t\t");
        let rows = Value::parse(actual.as_bytes())
            .unwrap()
            .get("rows")
            .unwrap();
        assert_eq!(rows.children().count(), 1);
        let r = rows.children().next().unwrap().value;
        assert_eq!(r.text("name"), "Plan  A");
        assert_eq!(r.text("preview"), "useful preview");
        assert!(f.query("all\t\tOTHER").contains("Other project"));
        assert!(!f.query("here\t\tother").contains("Other project"));
        assert!(page(&f.0, Path::new("/test"), "all\t1:../escape\t").is_err());
    }

    #[test]
    fn tied_timestamps_and_empty_search_pages_continue() {
        let f = Fixture::new("pages");
        for i in 0..=SAMPLE {
            let path = f.file(i);
            fs::write(
                &path,
                if i == 0 {
                    r#"{"type":"user","message":{"content":"only match"}}"#
                } else {
                    r#"{"type":"user","message":{"content":"other"}}"#
                },
            )
            .unwrap();
            File::options()
                .write(true)
                .open(&path)
                .unwrap()
                .set_modified(UNIX_EPOCH + Duration::from_secs(99))
                .unwrap();
        }
        let page1 = f.query("all\t\t");
        let root = Value::parse(page1.as_bytes()).unwrap();
        assert_eq!(root.get("rows").unwrap().children().count(), PAGE);
        let page2 = f.query(&format!("all\t{}\t", root.text("next")));
        assert!(!page2.contains(&root.text("next")));
        assert!(page2.contains("000000000226"));
        let empty = f.query("all\t\tonly match");
        let root = Value::parse(empty.as_bytes()).unwrap();
        assert_eq!(root.get("rows").unwrap().children().count(), 0);
        assert!(!root.text("next").is_empty());
        let last = f.query(&format!("all\t{}\tonly match", root.text("next")));
        assert!(last.contains("000000000000"));
        assert!(
            Value::parse(last.as_bytes())
                .unwrap()
                .text("next")
                .is_empty()
        );
    }
}
