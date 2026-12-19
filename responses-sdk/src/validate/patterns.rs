//! The finite set of regexes in the pinned contract. An unknown expression
//! is an unsupported schema, never an implicit match.
fn trim_js(s: &str) -> &str {
    s.trim_start_matches(|c: char| (c.is_whitespace() && c != '\u{85}') || c == '\u{feff}')
}
fn data_url(s: &str, media: &[&str]) -> bool {
    let Some((head, payload)) = trim_js(s)
        .strip_prefix("data:")
        .and_then(|v| v.split_once(','))
    else {
        return false;
    };
    let mut parts = head.split(';');
    if !media.contains(&parts.next().unwrap_or_default()) {
        return false;
    }
    let mut base64 = false;
    for part in parts {
        if !base64 && part.eq_ignore_ascii_case("base64") {
            base64 = true;
        } else if !part.split_once('=').is_some_and(|(k, _)| !k.is_empty()) {
            return false;
        }
    }
    base64
        && trim_js(payload)
            .as_bytes()
            .first()
            .is_some_and(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/'))
}
pub fn matches(pattern: &str, s: &str) -> bool {
    let alphabet = |extra: &str| {
        !s.is_empty()
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || extra.as_bytes().contains(&b))
    };
    match pattern {
        "(Z|[+]00:00)$" => s.ends_with('Z') || s.ends_with("+00:00"),
        "Z$" => s.ends_with('Z'),
        "[^A-Za-z0-9._~:-]" => !s.is_empty() && !alphabet("._~:-"),
        r"^(?![\s\S]*[\r\n])[a-zA-Z0-9_.-]+$" | "^[A-Za-z0-9_.-]+$" => alphabet("_.-"),
        "^[A-Za-z0-9._~:-]+$" => alphabet("._~:-"),
        "^[A-Za-z][A-Za-z0-9_-]*$" => alphabet("_-") && s.as_bytes()[0].is_ascii_alphabetic(),
        "^[a-zA-Z0-9_-]+$" => alphabet("_-"),
        r"^\s*data:audio/(?:pcm|wav|wave|x-wav|mp4|m4a|x-m4a)(?:;[^;,=]+=[^;,]*)*;[Bb][Aa][Ss][Ee]64(?:;[^;,=]+=[^;,]*)*,\s*[A-Za-z0-9+/]" => {
            data_url(
                s,
                &[
                    "audio/pcm",
                    "audio/wav",
                    "audio/wave",
                    "audio/x-wav",
                    "audio/mp4",
                    "audio/m4a",
                    "audio/x-m4a",
                ],
            )
        }
        r"^\s*data:image/(?:png|jpeg)(?:;[^;,=]+=[^;,]*)*;[Bb][Aa][Ss][Ee]64(?:;[^;,=]+=[^;,]*)*,\s*[A-Za-z0-9+/]" => {
            data_url(s, &["image/png", "image/jpeg"])
        }
        r"^\s*data:audio/pcm;" => trim_js(s).starts_with("data:audio/pcm;"),
        "^data:" => s.starts_with("data:"),
        "^data:audio/pcm;" => s.starts_with("data:audio/pcm;"),
        "^file[a-zA-Z0-9_-]*$" => s.starts_with("file") && alphabet("_-"),
        "^tunnel_[a-z0-9]{32}$" => s.strip_prefix("tunnel_").is_some_and(|v| {
            v.len() == 32
                && v.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        }),
        p if p.starts_with("^data:(?:audio/") && p.ends_with(");") => {
            let Some((kind, _)) = s.strip_prefix("data:").and_then(|s| s.split_once(';')) else {
                return false;
            };
            p[9..p.len() - 2].split('|').any(|x| x == kind)
        }
        other => panic!("unsupported pinned pattern {other}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Json;
    use std::{collections::BTreeSet, process::Command};
    fn collect<'a>(v: &'a Json, out: &mut BTreeSet<&'a str>) {
        if let Some(p) = v.get("pattern").and_then(Json::as_str) {
            out.insert(p);
        }
        for (_, v) in v.as_object().unwrap_or_default() {
            collect(v, out);
        }
        for v in v.as_array().unwrap_or_default() {
            collect(v, out);
        }
    }

    #[test]
    #[ignore = "independent comparison requires Node, run with cargo test --lib -- --ignored"]
    fn all_patterns_against_javascript() {
        let mut patterns = BTreeSet::new();
        for v in super::super::SCHEMAS.values() {
            collect(v, &mut patterns);
        }
        let mut corpus = BTreeSet::new();
        for seed in [
            "",
            "a",
            "_",
            "b2",
            "a+b",
            " .",
            "x_y-",
            "hello.1",
            "Z",
            "+00:00",
            "file",
            "file_2",
            "tunnel_0123456789abcdef0123456789abcdef",
            "data:image/png;base64,A",
            "data:image/jpeg;size=0;BASE64;k=v, /",
            "data:audio/wav;base64,+",
            "data:audio/pcm;rate=8000;base64,A",
            "data:audio/ogg;",
            "data:audio/mp3;",
            "data:audio/m4a;",
            "data:audio/webm;",
            "data:audio/wave;",
            "data:audio/pcm;",
            "data:image/jpeg;base64,",
            "data:audio/pcm;base64,?",
        ] {
            for suffix in ["", "\r", "\n", "\u{feff}", ":", "+", "é", "_", "~"] {
                corpus.insert([seed, suffix].concat());
                corpus.insert([suffix, seed].concat());
            }
        }
        let list = |s: &BTreeSet<&str>| {
            Json::Array(s.iter().map(|x| Json::String(String::from(*x))).collect()).to_text()
        };
        let samples = corpus.iter().map(String::as_str).collect();
        let reference=Command::new("node").args(["-e",r#"const [patterns, samples]=process.argv.slice(1).map(JSON.parse);for(const p of patterns){let re=new RegExp(p,"u");process.stdout.write(samples.map(s=>Number(re.test(s))).join(""))}"#,&list(&patterns),&list(&samples)]).output().unwrap();
        assert!(reference.status.success());
        let mut bits = reference.stdout.iter();
        for p in patterns {
            for s in &samples {
                assert_eq!(
                    matches(p, s),
                    *bits.next().unwrap() == b'1',
                    "regex {p} for {s:?}"
                );
            }
        }
        assert!(bits.next().is_none());
        println!("{} independent regex comparisons", reference.stdout.len());
    }
}
