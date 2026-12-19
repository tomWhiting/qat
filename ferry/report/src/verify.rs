//! Runs a generated crate's conformance binary over the replay and fixture
//! transcripts and records one line per case in `verified.json`.

use std::fmt::Write as _;
use std::path::Path;
use std::process::Command;

use ferry_rt::Json;

/// Cases run and cases with no failure, for one transcript.
pub struct Tier {
    pub name: &'static str,
    pub run: usize,
    pub passed: usize,
}

/// Builds the crate, runs both transcripts and writes `verified.json`.
/// A transcript whose runner printed nothing is an error: the crate did not
/// build or the runner did not start, and its stderr says which.
pub fn verify(krate: &Path, cases: &Path) -> Result<Vec<Tier>, String> {
    let mut lines: Vec<String> = Vec::new();
    let mut tiers = Vec::new();
    for (name, file) in [("replay", "replay.json"), ("fixture", "fixtures.json")] {
        let path = cases.join(file);
        let path = path
            .canonicalize()
            .map_err(|error| format!("{}: {error}", path.display()))?;
        let output = Command::new("cargo")
            .args(["run", "--offline", "--quiet", "--bin", "conform", "--"])
            .arg(&path)
            .current_dir(krate)
            .output()
            .map_err(|error| format!("cargo: {error}"))?;
        let declared = std::fs::read(&path)
            .ok()
            .and_then(|bytes| Json::parse(&bytes).ok())
            .and_then(|json| {
                json.get("cases")
                    .and_then(Json::as_array)
                    .map(<[Json]>::len)
            })
            .unwrap_or(0);
        let mut tier = Tier {
            name,
            run: 0,
            passed: 0,
        };
        for line in String::from_utf8_lossy(&output.stdout).lines() {
            let Some(result) = line
                .starts_with('{')
                .then(|| Json::parse(line.as_bytes()).ok())
                .flatten()
            else {
                continue;
            };
            let failures = result
                .get("failures")
                .and_then(Json::as_array)
                .unwrap_or(&[]);
            tier.run += 1;
            tier.passed += usize::from(failures.is_empty());
            let mut text = format!("{{\"tier\":{}", Json::String(name.to_owned()).to_text());
            for key in ["name", "op", "request", "response", "failures"] {
                let value = result.get(key).cloned().unwrap_or(Json::Null);
                let _ = write!(
                    text,
                    ",{}:{}",
                    Json::String(key.to_owned()).to_text(),
                    value.to_text()
                );
            }
            text.push('}');
            lines.push(text);
        }
        if tier.run != declared {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let shown: String = stderr.chars().take(4000).collect();
            return Err(format!(
                "{name}: the runner reported {} of {declared} cases\n{shown}",
                tier.run
            ));
        }
        tiers.push(tier);
    }
    let body = format!("{{\"cases\":[\n{}\n]}}\n", lines.join(",\n"));
    std::fs::write(krate.join("verified.json"), body)
        .map_err(|error| format!("verified.json: {error}"))?;
    Ok(tiers)
}
