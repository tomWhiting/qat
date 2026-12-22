use super::*;
use crate::json::Json;
use lodestone_json::Value;

#[expect(
    clippy::disallowed_types,
    reason = "up to 48 bounded search excerpts per view"
)]
pub(super) struct Hit {
    pub turn: String,
    pub item: String,
    pub(super) kind: String,
    pub(super) text: String,
    full: bool,
    private: bool,
    pub(super) offset: isize,
}
impl Hit {
    pub(super) fn preview(found: roost_client::history::Found) -> Self {
        Self {
            turn: found.turn,
            item: found.item,
            kind: found.kind,
            text: found.text,
            full: false,
            private: false,
            offset: 0,
        }
    }
}

/// The row of a page kept in a file where `query` first shows, counted
/// from the top of the page's rows at this width.
pub(super) fn passage(
    message: &mut Message,
    cols: usize,
    rich: bool,
    query: &str,
) -> Option<usize> {
    if message.file.is_none() || cols == 0 || query.is_empty() {
        return None;
    }
    if !message.held() {
        message.cols = 0;
    }
    message.current(cols);
    message.prepare(cols, rich);
    let data = selection::bytes(message);
    let query = query.as_bytes();
    let at = data.windows(query.len()).position(|part| part == query)?;
    let line = message.line();
    let (mut low, mut high) = (0, message.height);
    while low < high {
        let middle = (low + high) / 2;
        if line.offset(middle + 1) > at {
            high = middle;
        } else {
            low = middle + 1;
        }
    }
    Some(low + message.head())
}

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    reason = "one helper per task, 48 search excerpts, one draft per slot"
)]
impl View {
    /// The row, under its heading, where a page kept in a file first shows
    /// the search text. A page is long, so its first row is rarely the hit.
    fn passage(&mut self, id: u64) -> Option<usize> {
        let (cols, rich) = (self.pointer.w.saturating_sub(2), self.rich);
        passage(self.messages.get_mut(&id)?, cols, rich, &self.query)
    }
    /// The held message, and the call within it, that the chosen hit names
    /// and that shows the search text.
    fn hit_shown(&mut self) -> Option<(u64, Option<u64>)> {
        let hit = &self.hits[self.hit];
        let holds = |key: &str, body: &str| {
            key == hit.item && !body.ends_with("[item clipped]") && body.contains(&self.query)
        };
        let mut long = None;
        let found = self.messages.iter().find_map(|(&id, m)| {
            if hit.item.is_empty() || m.turn != hit.turn {
                None
            } else if let Some(call) = m.calls.iter().find(|c| holds(&c.key, &c.body)) {
                Some((id, Some(call.id)))
            } else if let Some(held) = &m.file {
                if m.key == hit.item {
                    long = Some((id, held.source.clone()));
                }
                None
            } else {
                holds(&m.key, &m.body).then_some((id, None))
            }
        });
        found.or_else(|| {
            // Each page of a long item is read in turn and let go. The
            // first one holding the text is the one to show.
            let (id, source) = long?;
            let mut buffer = [0; (roost_core::source::PAGE + roost_core::source::LOOK) as usize];
            let page = (0..source.count().min(window::PAGES)).find(|n| {
                let read = source.nth(*n).read_into(&mut buffer);
                read.is_ok_and(|text| text.contains(&self.query))
            })?;
            Some((window::page(&mut self.messages, id, page), None))
        })
    }
    /// The call a hit names, when a file keeps that call's output.
    fn output_of(&self, hit: usize) -> Option<u64> {
        let hit = self.hits.get(hit)?;
        self.messages
            .values()
            .filter(|m| !hit.item.is_empty() && m.turn == hit.turn)
            .flat_map(|m| m.calls.iter())
            .find(|call| call.key == hit.item && self.has_output(call.id))
            .map(|call| call.id)
    }
    // A private page uses the existing scroll and copy controls. No item IDs,
    // transcript insertion, automatic speech, or ability to fork from a result.
    fn private_page(&mut self, title: &str, text: String) {
        self.query.clear();
        self.notice.clear();
        self.hits.clear();
        self.hit = 0;
        self.hits.push(Hit {
            item: String::new(),
            turn: String::new(),
            kind: title.into(),
            text,
            full: true,
            private: true,
            offset: 0,
        });
    }
    pub(super) fn touchstone(&mut self, action: &str) -> bool {
        let thread = &self.meta[self.slot - 1].thread;
        if thread.is_empty() {
            self.notice = "Open a saved conversation first".into();
            return false;
        }
        let comment = action.strip_prefix("comment ");
        let request = if matches!(action, "keep" | "comments") || comment.is_some() {
            // With nothing chosen the backend decides what the last reply
            // is. A view never guesses from the items it happens to hold.
            let ids = match self.selection.references(&self.messages) {
                Ok(Some(ids)) => Some(ids),
                Ok(None) if action == "comments" => {
                    self.notice =
                        "Select conversation text first · or /comments TEXT to search".into();
                    return false;
                }
                Ok(None) if comment.is_some() => {
                    self.notice = "Select conversation text first".into();
                    return false;
                }
                Ok(None) => self.selected.map(|id| window::id(id).to_string()),
                Err(error) => {
                    self.notice = error.into();
                    return false;
                }
            };
            if let Some(note) = comment {
                format!(
                    "{thread}\tcomment {}@{} {note}",
                    self.rev,
                    ids.unwrap_or_default()
                )
            } else if action == "comments" {
                format!(
                    "{thread}\tcomments {}@{}",
                    self.rev,
                    ids.unwrap_or_default()
                )
            } else {
                keep_request(thread, self.rev, ids.as_deref())
            }
        } else {
            format!("{thread}\t{action}")
        };
        let edit = action.starts_with("edit ").then(|| thread.clone());
        if !self.start_job(Task::Touchstone, &request) {
            return false;
        }
        if let Some(thread) = edit {
            self.hits.clear();
            self.note = Some(Box::new(note::Note::opening(thread)));
        }
        true
    }
    pub(super) fn inspect_protocol(&mut self, filter: &str) -> bool {
        use std::fmt::Write as _;
        let name = self.provider.split_whitespace().next().unwrap_or("");
        let Some((version, methods)) = crate::protocol::catalog(name) else {
            self.notice = "No built-in protocol catalogue for this provider".into();
            return false;
        };
        let filter = filter.to_ascii_lowercase();
        let mut page = String::new();
        for m in methods
            .iter()
            .filter(|m| crate::protocol::matches(m, &filter))
        {
            let _ = write!(page, "{}  {:?} · {:?}", m.name, m.direction, m.exposure);
            if crate::protocol::call_route(name, m) {
                page.push_str(" · /call");
            }
            if !m.required.is_empty() {
                let _ = write!(page, " · requires {}", m.required.join(", "));
            }
            if !filter.is_empty() && !m.fields.is_empty() {
                let _ = write!(page, "\n  fields  {}", m.fields.join(", "));
            }
            page.push('\n');
        }
        if page.is_empty() {
            self.notice = "No matching protocol entries".into();
            return false;
        }
        self.private_page(&format!("{name}  {version}  ·  protocol"), page);
        true
    }
    pub(super) fn private_job_pending(&self) -> bool {
        self.jobs.iter().any(|j| {
            matches!(
                j.task,
                Task::Search | Task::Call | Task::Activity | Task::Touchstone
            )
        })
    }
    pub(super) fn start_job(&mut self, task: Task, query: &str) -> bool {
        if matches!(
            task,
            Task::Search | Task::Call | Task::Activity | Task::Touchstone
        ) && self.private_job_pending()
        {
            self.notice = "Already waiting for results · Esc stops waiting".into();
            return false;
        }
        if let Some(i) = self.jobs.iter().position(|j| j.task == task) {
            if task == Task::Dictate {
                self.jobs[i].finish();
                return true;
            }
            self.jobs.remove(i);
            if task == Task::Read {
                return true;
            }
        }
        let selection = if task == Task::Copy && !query.is_empty() {
            Some(query.to_owned())
        } else if task == Task::Copy
            && let Some(review) = self.reply.as_ref().and_then(|r| r.review.as_ref())
        {
            Some(review.copy().to_owned())
        } else if matches!(task, Task::Copy | Task::Read)
            && self.hits.is_empty()
            && self.details.is_none()
        {
            match self
                .selection
                .copy(&self.messages, &self.drafts[&self.slot].text)
            {
                Ok(text) => text,
                Err(reason) => {
                    self.notice = reason.into();
                    return false;
                }
            }
        } else {
            None
        };
        let held;
        let (turn, id, text) = if let Some(text) = selection.as_deref() {
            ("", "", text)
        } else if matches!(task, Task::Read | Task::Copy | Task::Get) {
            if let Some(hit) = self.hits.get(self.hit) {
                (hit.turn.as_str(), hit.item.as_str(), hit.text.as_str())
            } else if let Some(m) = self
                .selected
                .and_then(|id| self.messages.get(&id))
                .or_else(|| self.messages.values().rev().find(|m| m.kind == "agent"))
            {
                held = m.text();
                let key = m.subject().map_or(m.key.as_str(), |c| c.key.as_str());
                (m.turn.as_str(), key, &*held)
            } else {
                self.notice = "No reply to read or copy yet".into();
                return false;
            }
        } else {
            ("", "", query)
        };
        match Job::launch(
            task,
            self.slot,
            &self.meta[self.slot - 1].thread,
            (turn, id),
            text,
            &self.endpoint,
            self.voice,
        ) {
            Ok(job) => {
                if task == Task::Dictate {
                    self.notice.clear();
                    self.drafts.get_mut(&self.slot).unwrap().listen()
                }
                if task == Task::Recent {
                    self.picker = Some(Picker::loading(&self.provider))
                }
                self.jobs.push(job);
                if task == Task::Search {
                    self.query = query.into();
                    self.hits.clear();
                    self.hit = 0;
                }
                true
            }
            Err(e) => {
                self.notice = e.to_string();
                false
            }
        }
    }
    fn apply_words(&mut self, slot: usize, words: &str) -> Result<(), &'static str> {
        let draft = self.drafts.get_mut(&slot).unwrap();
        let caret = draft.caret;
        let from = draft.recognise(wire::safe(words.trim_end_matches(['\n', '\r'])))?;
        if slot == self.slot && self.selection.revised(from) && caret <= from {
            draft.caret = caret;
        }
        Ok(())
    }
    pub(super) fn check_jobs(&mut self, now: Instant) -> bool {
        let mut changed = self.status.check(&self.endpoint);
        for i in (0..self.jobs.len()).rev() {
            changed |= self.jobs[i].finish_due(now);
            if let Some(revision) = self.jobs[i].revision() {
                let slot = self.jobs[i].slot;
                if let Err(reason) = self.apply_words(slot, &revision) {
                    self.notice = reason.into()
                }
                changed = true;
            }
            let Some(output) = self.jobs[i].check() else {
                continue;
            };
            let job = self.jobs.remove(i);
            changed = true;
            if job.task == Task::Copy && self.note.as_mut().is_some_and(|note| note.copied(&output))
            {
                continue;
            }
            if job.task == Task::Touchstone
                && let Some(note) = self.note.as_mut()
            {
                note.complete(output);
                continue;
            }
            let data = match output {
                Ok(s) => s,
                Err(e) => {
                    if job.task == Task::Dictate {
                        self.drafts
                            .get_mut(&job.slot)
                            .unwrap()
                            .stop_listening(false);
                    }
                    if matches!(job.task, Task::Device | Task::Route) {
                        if self.palette.as_ref().is_some_and(|p| p.pending(job.task)) {
                            self.palette = None;
                            self.notice = wire::safe(&e.to_string());
                        }
                        continue;
                    }
                    if job.task == Task::Recent {
                        self.picker = None;
                        self.notice = format!("Saved sessions unavailable · {e}");
                        continue;
                    }
                    if job.task == Task::Catalog {
                        if let Some(p) = &mut self.palette {
                            p.catalog("");
                        }
                        self.menu.failed();
                    }
                    self.notice = e.to_string();
                    continue;
                }
            };
            match job.task {
                Task::Device | Task::Route => {
                    if self.palette.as_ref().is_some_and(|p| p.pending(job.task)) {
                        let mut panel = self.palette.take().unwrap();
                        if job.task == Task::Device {
                            panel.devices(&data);
                            self.palette = Some(panel);
                        } else {
                            self.jump = panel.routed(&data);
                            if self.jump.is_none() {
                                self.notice = "Invalid project host".into();
                            }
                        }
                    }
                }
                Task::Status => unreachable!("status has a separate slot"),
                Task::Read => self.notice = "Speech finished".into(),
                Task::Copy => self.notice = "Copied".into(),
                Task::Open => self.notice = "Opened".into(),
                Task::Keys => {
                    self.notice = "Opened keybindings · Save, then Reload keybindings".into()
                }
                Task::Touchstone => {
                    if job.slot == self.slot {
                        if job.deferred {
                            self.notice = "Touchstone updated · /touchstone to review".into();
                            continue;
                        }
                        if let Some(sent) = job.comment.as_deref()
                            && data.starts_with("Comment saved ")
                            && let Some(draft) = self.drafts.get_mut(&job.slot)
                            && draft.text == sent
                        {
                            draft.accepted();
                            self.menu = Default::default();
                        }
                        if data.starts_with("Touchstones · ") {
                            self.palette = Some(palette::Palette::documents(&data, &self.provider));
                            continue;
                        }
                        // Only a complete, unchanged proposal gets an action.
                        let review = data.split_once('\n').and_then(|(head, body)| {
                            let token = head.strip_prefix("Review ")?;
                            Some((token.to_owned(), body.to_owned()))
                        });
                        if let Some((token, body)) = review {
                            self.private_page("Review Touchstone", body);
                            self.hits[0].item = token;
                        } else {
                            self.private_page("Touchstone", data);
                        }
                    }
                }
                Task::Activity => {
                    if job.slot == self.slot {
                        self.private_page("Subagents and tasks", data);
                    }
                }
                Task::Call => {
                    if job.slot == self.slot {
                        self.private_page("Provider response", data);
                    }
                }
                Task::Setting => {
                    self.refresh = true;
                    if job.slot == self.slot {
                        self.notice =
                            "Setting accepted · check current and next turn values".into();
                    }
                }
                Task::Catalog => {
                    if job.slot != self.slot {
                        continue;
                    }
                    self.catalog = None;
                    if self.provider.split_whitespace().any(|c| c == "skills")
                        && data.len() <= 256 * 1024
                        && !data.lines().any(|l| l.starts_with("error\tskill\t"))
                    {
                        self.menu.shortcuts(&data);
                        self.catalog = Some((Instant::now(), data.clone()));
                    }
                    if let Some(p) = &mut self.palette
                        && p.catalog(&data)
                    {
                        continue;
                    }
                    self.menu.catalog(&data);
                }
                Task::Dictate => {
                    let applied = if data.trim().is_empty() {
                        Err("No final speech returned · check draft")
                    } else {
                        self.apply_words(job.slot, &data)
                    };
                    let draft = self.drafts.get_mut(&job.slot).unwrap();
                    let after = draft.after_speech();
                    draft.stop_listening(false);
                    if let Err(reason) = applied {
                        self.notice = reason.into();
                    } else if job.slot != self.slot || matches!(after, editor::AfterSpeech::Review)
                    {
                        self.notice =
                            format!("Dictated into slot {} · review before sending", job.slot);
                    } else if !self.send_message_only(matches!(after, editor::AfterSpeech::Queue)) {
                        self.notice = "Check dictation · draft not sent".into();
                    }
                }
                Task::Get => {
                    if job.slot == self.slot
                        && let Some(hit) = self.hits.get_mut(self.hit)
                    {
                        if data.contains(&self.query) {
                            hit.full = true;
                            hit.text = data;
                            self.notice =
                                "Full message · Page Up/Down scroll · F2 read · Ctrl-Y copy".into();
                        } else {
                            self.notice = "Message changed since search".into()
                        }
                    }
                }
                Task::Recent => {
                    self.picker = self.picker.take().and_then(|p| p.saved(&data));
                    if self.picker.is_none() {
                        self.notice = "Invalid session page".into()
                    }
                }
                Task::Search => {
                    if self.slot != job.slot {
                        continue;
                    }
                    for line in data.lines().take(48) {
                        if let Ok(v) = Value::parse(line.as_bytes()) {
                            self.hits.push(Hit {
                                turn: v.text("turn"),
                                item: v.text("id"),
                                kind: v.text("kind"),
                                text: v.text("text"),
                                full: false,
                                private: false,
                                offset: 0,
                            });
                        }
                    }
                    if self.hits.is_empty() {
                        self.notice = "No history matches".into()
                    }
                }
            }
        }
        changed
    }
    pub(super) fn tool_key(&mut self, input: Input) -> bool {
        match input {
            Input::Key(Key::Escape, _) if !self.jobs.is_empty() => {
                if self.jobs.iter().any(|j| j.task == Task::Catalog) {
                    self.menu.failed();
                }
                let waiting = self
                    .jobs
                    .iter()
                    .any(|j| matches!(j.task, Task::Call | Task::Setting | Task::Touchstone));
                self.jobs.clear();
                self.notice = if waiting {
                    "Stopped waiting · provider may still act"
                } else {
                    "Cancelled"
                }
                .into();
            }
            Input::Key(Key::F(2), _) => {
                self.start_job(Task::Read, "");
            }
            // Neither key should act on a hidden chat draft when a
            // reader tries the note editor's baseline or save shortcut.
            Input::Key(Key::F(3 | 4), _)
                if self.hits.get(self.hit).is_some_and(|h| {
                    h.private && h.kind == "Touchstone" && note::target(&h.text).is_some()
                }) =>
            {
                self.notice = "Read only · e edits the note · Esc back to chat".into();
            }
            Input::Key(Key::F(3), _) => {
                self.start_job(Task::Dictate, "");
            }
            Input::Byte(25) => {
                self.start_job(Task::Copy, "");
            }
            Input::Key(Key::F(4), _) => {
                let d = self.drafts.get_mut(&self.slot).unwrap();
                d.auto = !d.auto;
                self.notice = if d.auto {
                    "Speak new replies · on"
                } else {
                    "Speak new replies · off"
                }
                .into()
            }
            _ if self.jobs.iter().any(|j| j.task == Task::Get) => {}
            _ if !self.hits.is_empty() => match input {
                Input::Key(Key::PageUp, _) => self.hits[self.hit].offset -= self.page() as isize,
                Input::Key(Key::PageDown, _) => self.hits[self.hit].offset += self.page() as isize,
                Input::Byte(24)
                    if self.hits[self.hit].kind == "you"
                        && self.hits[self.hit].full
                        && !self.hits[self.hit].turn.is_empty() =>
                {
                    let turn = self.hits[self.hit].turn.clone();
                    let text = self.hits[self.hit].text.clone();
                    self.edit_before(&turn, text);
                }
                Input::Key(Key::Escape, _) => self.hits.clear(),
                Input::Key(Key::Down, _) | Input::Byte(b'n') => {
                    self.hit = (self.hit + 1) % self.hits.len()
                }
                Input::Key(Key::Up, _) | Input::Byte(b'p') => {
                    self.hit = (self.hit + self.hits.len() - 1) % self.hits.len()
                }
                Input::Byte(b'f') if !self.hits[self.hit].turn.is_empty() => {
                    self.command("fork", &self.hits[self.hit].turn.clone());
                }
                Input::Byte(key @ (b'a' | b'd'))
                    if self.hits[self.hit].private && !self.hits[self.hit].item.is_empty() =>
                {
                    let action = if key == b'a' { "accept" } else { "decline" };
                    let request = format!("{action} {}", self.hits[self.hit].item);
                    if self.touchstone(&request) {
                        self.hits.clear();
                    }
                }
                Input::Byte(key @ (b'o' | b'w' | b'e'))
                    if self.hits[self.hit].private && self.hits[self.hit].kind == "Touchstone" =>
                {
                    let text = &self.hits[self.hit].text;
                    if let Some(id) = note::target(text) {
                        let current = text.starts_with("Current note ");
                        let action = match key {
                            b'o' if current => "preview",
                            b'w' if !current => "read-note",
                            b'e' => "edit",
                            _ => return true,
                        };
                        self.touchstone(&format!("{action} {id}"));
                    }
                }
                Input::Byte(10 | 13) if self.hits[self.hit].private => self.hits.clear(),
                Input::Byte(10 | 13) => {
                    // What the hit names may have left the host's window.
                    // It is read from where it went and looked for again.
                    let mut found = self.hit_shown();
                    if found.is_none() {
                        let (turn, item) = {
                            let hit = &self.hits[self.hit];
                            (hit.turn.clone(), hit.item.clone())
                        };
                        if !item.is_empty() && self.find_earlier(&turn, &item) {
                            found = self.hit_shown();
                        }
                    }
                    let hit = &self.hits[self.hit];
                    if let Some((id, call)) = found {
                        if let Some(message) = self.messages.get_mut(&id) {
                            // Show the matching call, not just its group.
                            message.folded = false;
                            message.cols = 0;
                            if let Some(target) =
                                message.calls.iter_mut().find(|c| Some(c.id) == call)
                            {
                                target.open = true;
                            }
                        }
                        self.focus(id, call);
                        // Start at the matching call, however far down
                        // its group it sits.
                        let row = self.passage(id).unwrap_or_else(|| self.row(id, call));
                        self.drafts.get_mut(&self.slot).unwrap().anchor = Some((id, row));
                        self.hits.clear()
                    } else if let Some(call) = self.output_of(self.hit) {
                        // The text is further into the call's output than
                        // its record holds. Open the whole of it there.
                        let query = self.query.clone();
                        if self.open_output(call, Some(&query)) {
                            self.hits.clear();
                        }
                    } else if !hit.item.is_empty() {
                        self.start_job(Task::Get, "");
                    } else {
                        self.notice = "Source has no message ID · F2 reads the excerpt".into();
                    }
                }
                _ => {}
            },
            _ => return false,
        }
        true
    }
    pub(super) fn render_hit(
        &mut self,
        rows: &mut impl RowSink,
        w: usize,
        h: usize,
    ) -> io::Result<()> {
        let hit = &self.hits[self.hit];
        if hit.private {
            field(
                rows,
                0,
                w,
                TEAL,
                &format!("  {}  ·  slot {}", hit.kind, self.slot),
            )?;
            let label = if hit.kind == "Touchstone"
                && hit.text.starts_with("Touchstone ")
                && note::target(&hit.text).is_some()
            {
                "  Pinned version · not the working file · e edits the current note"
            } else if hit.kind == "Touchstone" && hit.text.starts_with("Current note ") {
                "  Working file · read only · ID names the original binding"
            } else {
                "  Private view · outside chat history"
            };
            field(rows, 1, w, DIM, label)?;
        } else {
            field(
                rows,
                0,
                w,
                TEAL,
                &format!(
                    "  History  {}/{}{}  ·  {}   {}",
                    self.hit + 1,
                    self.hits.len(),
                    if self.hits.len() == 48 { "+" } else { "" },
                    match hit.kind.as_str() {
                        "agent" => self.meta[self.slot - 1].recipient(&self.default_agent),
                        "you" => &self.who,
                        _ => &hit.kind,
                    },
                    self.query
                ),
            )?;
            field(
                rows,
                1,
                w,
                DIM,
                &format!("  Turn {}    Item {}", hit.turn, hit.item),
            )?;
        }
        let mut styled = Vec::new();
        let start = hit.text.find(&self.query).unwrap_or(0);
        let (mut text, range) = message::editable(
            hit.text.as_bytes(),
            w - 2,
            start..start + self.query.len(),
            self.rich,
            &mut styled,
        );
        let start = range.start;
        text.select(range);
        let base = text.row(start).saturating_sub((h - 3) / 3);
        let skip = base
            .saturating_add_signed(hit.offset)
            .min(text.count().saturating_sub(h - 3));
        text.paint_rows(&mut Indent(rows, b"  "), skip, 2, h - 3)?;
        self.hits[self.hit].offset = skip as isize - base as isize;
        let hint = if !self.notice.is_empty() {
            &self.notice
        } else {
            self.pointer.bar = if self.hits[self.hit].private
                && !self.hits[self.hit].item.is_empty()
            {
                "  a Accept   d Decline   Page Up/Down scroll   Esc back"
            } else if self.hits[self.hit].kind == "Touchstone"
                && self.hits[self.hit].private
                && note::target(&self.hits[self.hit].text).is_some()
            {
                if self.hits[self.hit].text.starts_with("Current note ") {
                    "  o original   e edit current note   Page Up/Down scroll   ^Y copy   Esc back"
                } else {
                    "  w working file   e edit current note   Page Up/Down scroll   ^Y copy   Esc back"
                }
            } else if self.hits[self.hit].private {
                "  Page Up/Down scroll   ^Y copy   Esc back"
            } else {
                "  ↑ ↓ matches   Enter open   f fork   F2 read   ^Y copy   Esc back"
            };
            self.pointer.bar
        };
        field(rows, h - 1, w, GOLD, hint)
    }
}

/// A keep names the conversation and the generation this view has seen,
/// with or without a selection. A view that is behind then keeps nothing
/// from a conversation another view has advanced.
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "one short request per keep"
)]
fn keep_request(thread: &str, rev: u64, ids: Option<&str>) -> String {
    format!("{thread}\tkeep {rev}@{}", ids.unwrap_or_default())
}

#[test]
fn a_keep_names_the_view_generation_with_or_without_a_selection() {
    assert_eq!(
        keep_request("t1", 7, Some("3,4:0..5")),
        "t1\tkeep 7@3,4:0..5"
    );
    // With nothing selected the backend chooses, but only for the
    // conversation this view has actually seen.
    assert_eq!(keep_request("t1", 7, None), "t1\tkeep 7@");
}
