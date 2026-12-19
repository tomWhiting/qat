//! A reference names exact bytes. A result gets its own path, never an implicit
//! right to replace the source. All review operations are local.
use super::*;

pub(super) type Input = (Pin, Option<Range<usize>>);

pub(super) fn source((pin, span): &Input) -> Source<'_> {
    Source {
        bytes: span.clone(),
        ..pin.source()
    }
}

pub(super) struct Job {
    pub branch: String,
    pub tip: String,
    status: String,
    path: String,
    base: String,
    proposal: String,
    accepted: String,
    pub details: String,
}

impl Job {
    pub fn start(repo: &History, id: &str, inputs: &[Input], origin: &str) -> io::Result<Self> {
        let branch = format!("job-{id}");
        let base = &inputs[0].0;
        let mut details = String::new();
        for (pin, bytes) in inputs {
            write!(details, "Input: {}:{}", pin.revision, pin.path).unwrap();
            if let Some(r) = bytes {
                write!(details, ":{}..{}", r.start, r.end).unwrap();
            }
            details.push('\n');
        }
        repo.fork(&branch, origin)?;
        writeln!(details, "Origin: {origin}").unwrap();
        Ok(Self {
            branch,
            tip: origin.into(),
            status: String::new(),
            path: base.path.clone(),
            base: base.revision.clone(),
            proposal: String::new(),
            accepted: String::new(),
            details,
        })
    }

    fn receipt(&self, status: &str) -> String {
        format!(
            "{}\t{}\t{}\t{}\t{}\t{}\n{}",
            self.branch, status, self.path, self.base, self.proposal, self.accepted, self.details
        )
    }

    pub fn save(&mut self, repo: &History, status: &str) -> io::Result<()> {
        self.tip = repo.event(&self.branch, &self.tip, &self.receipt(status))?;
        Ok(())
    }

    pub fn propose(&self, repo: &History, text: &str) -> io::Result<()> {
        // The body, the provider receipt and its published status share one commit.
        let tip = repo.tip(&self.branch)?;
        if tip != self.tip && repo.receipt(&self.branch)? != self.tip {
            return Err(io::Error::other("Assignment changed during execution"));
        }
        let result = repo.observed(
            &self.branch,
            &tip,
            &stamp(0)?,
            text,
            &self.receipt("proposed"),
        )?;
        repo.update_worktree(&self.branch, &tip, &result.revision)
    }

    fn load(repo: &History, id: &str) -> io::Result<Self> {
        if id.is_empty() || id.len() > 32 || !id.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err(io::Error::other("Expected Touchstone ID"));
        }
        let branch = format!("job-{id}");
        let tip = repo.tip(&branch)?;
        let receipt_id = repo.receipt(&branch)?;
        let raw = repo.description(&receipt_id)?;
        let invalid = || io::Error::other("Incomplete assignment record · inspect branch");
        let (_, receipt) = raw
            .split_once(&format!("\n{branch}\t"))
            .ok_or_else(invalid)?;
        let (head, details) = receipt.split_once('\n').ok_or_else(invalid)?;
        let fields = head.split('\t').collect::<Vec<_>>();
        let [status, path, base, proposal, accepted] = fields[..] else {
            return Err(invalid());
        };
        let mut job = Self {
            branch,
            tip,
            status: status.into(),
            path: path.into(),
            base: base.into(),
            proposal: proposal.into(),
            accepted: accepted.into(),
            details: details.into(),
        };
        if status == "proposed" {
            if job.proposal.is_empty() {
                job.proposal.clone_from(&receipt_id);
                job.path = raw
                    .lines()
                    .find_map(|l| l.strip_prefix("Body: "))
                    .ok_or_else(invalid)?
                    .into();
            }
            // The main commit is authoritative if we died before updating the receipt.
            if let Some(pin) = capture::lookup(repo, &format!("adopted-{id}"))? {
                job.adopt(repo, pin)?;
            }
        }
        Ok(job)
    }

    fn adopt(&mut self, repo: &History, pin: Pin) -> io::Result<()> {
        writeln!(self.details, "Source: {}:{}", self.proposal, self.path).unwrap();
        self.path = pin.path;
        self.accepted = pin.revision;
        self.status = "accepted".into();
        self.save(repo, "accepted")
    }

    fn inputs(&self) -> io::Result<Vec<Input>> {
        if self.status == "pinned" {
            return self
                .details
                .lines()
                .filter_map(|l| l.strip_prefix("Input: "))
                .map(|value| {
                    let (revision, rest) = value
                        .split_once(':')
                        .ok_or_else(|| io::Error::other("Bad pin"))?;
                    let (path, bytes) = rest.split_once(':').unwrap_or((rest, ""));
                    Ok((
                        Pin {
                            revision: revision.into(),
                            path: path.into(),
                        },
                        if bytes.is_empty() {
                            None
                        } else {
                            Some(range(bytes)?)
                        },
                    ))
                })
                .collect();
        }
        let revision = if self.status == "accepted" {
            &self.accepted
        } else {
            &self.proposal
        };
        if revision.is_empty() {
            return Err(io::Error::other("No result yet"));
        }
        Ok(vec![(
            Pin {
                revision: revision.clone(),
                path: self.path.clone(),
            },
            None,
        )])
    }
}

pub(super) fn resolve(repo: &History, reference: &str) -> io::Result<Vec<Input>> {
    // Git already supplies a portable address. Accept it without creating a pin.
    if reference.contains('/') {
        let (revision, rest) = reference
            .split_once(':')
            .filter(|(v, _)| v.len() == 40)
            .map_or((None, reference), |(v, r)| (Some(v), r));
        let (path, bytes) = rest.split_once(':').unwrap_or((rest, ""));
        let pin = match revision {
            Some(revision) => Pin {
                revision: revision.into(),
                path: path.into(),
            },
            None => repo.original(path)?,
        };
        let item = (
            pin,
            if bytes.is_empty() {
                None
            } else {
                Some(range(bytes)?)
            },
        );
        repo.read(&source(&item))?;
        return Ok(vec![item]);
    }
    let (id, bytes) = reference.split_once(':').unwrap_or((reference, ""));
    let (id, current) = id
        .strip_suffix("@current")
        .map_or((id, false), |s| (s, true));
    let job = Job::load(repo, id)?;
    let mut inputs = job.inputs()?;
    if current || !bytes.is_empty() {
        let [(pin, span @ None)] = inputs.as_mut_slice() else {
            return Err(io::Error::other("Select one whole document first"));
        };
        if current {
            if !matches!(job.status.as_str(), "pinned" | "accepted") {
                return Err(io::Error::other("No editable main document"));
            }
            pin.revision = repo.tip(repo.branch())?;
        }
        if !bytes.is_empty() {
            *span = Some(range(bytes)?);
        }
    }
    Ok(inputs)
}

pub(super) fn review(
    repo: &History,
    root: &Path,
    op: &str,
    args: &str,
    shared: &Shared,
    slot: usize,
) -> io::Result<String> {
    if matches!(op, "" | "list") {
        let mut out = String::from("Touchstones · open ID · work ID TASK\n");
        if !args.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(io::Error::other("Use list [ID prefix]"));
        }
        let page = repo.recent(&format!("job-{args}"))?;
        let mut fields = page.split_terminator('\0');
        while let (Some(name), Some(body)) = (fields.next(), fields.next()) {
            let name = name.trim();
            let Some(id) = name.strip_prefix("job-") else {
                continue;
            };
            let fallback;
            let body = if body.lines().any(|l| l.trim_start().starts_with(name)) {
                body
            } else {
                fallback = repo
                    .receipt(name)
                    .and_then(|id| repo.description(&id))
                    .unwrap_or_default();
                &fallback
            };
            let mut header = body
                .lines()
                .map(str::trim_start)
                .find(|l| l.starts_with(name))
                .unwrap_or("")
                .split('\t')
                .skip(1);
            let status = header.next().unwrap_or("incomplete");
            let path = body
                .lines()
                .find_map(|l| l.trim_start().strip_prefix("Body: "))
                .or_else(|| header.next())
                .unwrap_or("inspect");
            let running = shared
                .lock()
                .unwrap()
                .scoped
                .iter()
                .any(|(s, k)| *s == slot && k == id);
            writeln!(
                out,
                "{id}  {}  {path}",
                if running { "running" } else { status }
            )
            .unwrap();
        }
        return Ok(out);
    }
    if op == "append" {
        let (from, to) = args
            .split_once(' ')
            .ok_or_else(|| io::Error::other("Use append SOURCE DESTINATION"))?;
        let inputs = resolve(repo, from)?;
        let [input] = inputs.as_slice() else {
            return Err(io::Error::other("Select one passage"));
        };
        let targets = resolve(repo, &format!("{to}@current"))?;
        let current = source(&targets[0]);
        let src = source(input);
        let mut body = repo.read(&current)?;
        body.push_str(&repo.read(&src)?);
        let pin = repo.accept(repo.branch(), &current, &src, &body)?;
        return Ok(format!(
            "Saved {}\n{}",
            pin.revision,
            root.join(pin.path).display()
        ));
    }
    let page;
    let id = if op == "preview" && args.is_empty() {
        page = repo.recent("job-")?;
        page.split('\0')
            .next()
            .and_then(|n| n.strip_prefix("job-"))
            .ok_or_else(|| io::Error::other("No Touchstones yet"))?
    } else {
        args
    };
    if op == "open" {
        let mut out = format!("Touchstone {id}");
        for input in resolve(repo, id)? {
            out.push('\n');
            out.push_str(&repo.read(&source(&input))?);
        }
        return Ok(out);
    }
    let mut job = Job::load(repo, id)?;
    if op == "preview" {
        let mut out = String::new();
        if job.status == "proposed" {
            writeln!(out, "Review {id}").unwrap();
        }
        writeln!(out, "Touchstone {id} · {}", job.status).unwrap();
        writeln!(out, "Branch: {}", job.branch).unwrap();
        if job.status == "interactive" {
            writeln!(
                out,
                "Checkout: {}\nTip: {}",
                root.with_file_name(&job.branch).display(),
                job.tip
            )
            .unwrap();
        }
        if job.status == "pinned" || !job.proposal.is_empty() {
            for input in job.inputs()? {
                write!(out, "{}:{}", input.0.revision, input.0.path).unwrap();
                if let Some(span) = &input.1 {
                    write!(out, ":{}..{}", span.start, span.end).unwrap();
                }
                writeln!(out, "\n{}\n", repo.read(&source(&input))?).unwrap();
            }
        }
        out.push_str(&job.details);
        return Ok(out);
    }
    if op == "accept" && job.status == "accepted" {
        return Ok(format!("Already accepted {id} · {}", job.accepted));
    }
    if job.status != "proposed" {
        return Err(io::Error::other("Select a proposal first"));
    }
    if op == "decline" {
        job.save(repo, "declined")?;
        return Ok(format!("Declined {id} · original unchanged"));
    }
    if op != "accept" {
        return Err(io::Error::other("Expected accept or decline"));
    }
    let text = repo.read(&source(&job.inputs()?[0]))?;
    let facts = format!(
        "Role: assistant\nSource: {}:{}\nObservation: adopted-{id}\n",
        job.proposal, job.path
    );
    let pin = repo.observed(
        repo.branch(),
        &repo.tip(repo.branch())?,
        &stamp(0)?,
        &text,
        &facts,
    )?;
    job.adopt(repo, pin)?;
    Ok(format!(
        "Accepted {id} · {}\n{}",
        job.accepted,
        root.join(job.path).display()
    ))
}
