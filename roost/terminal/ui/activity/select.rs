//! Choosing, opening and keeping hold of tool rows from the keyboard and
//! pointer. What is open belongs to each call. What is chosen belongs to
//! the view.
use super::*;

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    reason = "selection over the bounded view and one status notice"
)]
impl View {
    /// Every row a key can land on: each group, then the calls of an open
    /// group that holds more than one.
    fn stops(&self) -> Vec<(u64, Option<u64>)> {
        let mut stops = Vec::new();
        for (&id, message) in self.messages.iter().filter(|(_, m)| m.tool()) {
            stops.push((id, None));
            if !message.folded && message.calls.len() > 1 {
                stops.extend(message.calls.iter().map(|c| (id, Some(c.id))));
            }
        }
        stops
    }
    pub(in crate::ui) fn focus(&mut self, group: u64, call: Option<u64>) {
        if let Some(old) = self.selected.and_then(|id| self.messages.get_mut(&id))
            && old.focus.take().is_some()
        {
            old.cols = 0;
        }
        self.selected = Some(group);
        let Some(message) = self.messages.get_mut(&group) else {
            return;
        };
        // A group of one is its call. It has no row of its own to choose.
        let call = call.filter(|_| message.calls.len() > 1);
        if message.focus != call {
            message.focus = call;
            message.cols = 0;
        }
        if chrome::quiet() {
            let count = message.calls.len();
            let subject =
                match call.and_then(|id| message.calls.binary_search_by_key(&id, |c| c.id).ok()) {
                    Some(index) => format!("Call {}/{count}", index + 1),
                    None if count == 1 => "Call".into(),
                    None => format!("{count} tools"),
                };
            self.notice = format!(
                "{subject}  ·  {} details  {} copy  {} toggle",
                self.keymap.hint("details"),
                self.keymap.hint("copy"),
                self.keymap.hint("fold")
            );
            return;
        }
        // A call is named by its own title, a group by what it holds.
        let label = match message.subject() {
            Some(c) if call.is_some() || message.calls.len() == 1 => {
                c.body.lines().next().unwrap_or("").to_owned()
            }
            _ => message.summary.clone(),
        };
        self.notice = format!(
            "{label}  ·  {} open or close  {} details  {} copy",
            self.keymap.hint("fold"),
            self.keymap.hint("details"),
            self.keymap.hint("copy")
        );
    }
    /// Move to the tool row before or after the selected one and keep it on
    /// screen. With nothing selected, start from the newest.
    pub(in crate::ui) fn step(&mut self, back: bool) {
        let stops = self.stops();
        if stops.is_empty() {
            self.notice = "No tool activity in this conversation yet".into();
            return;
        }
        let current = self.selected.and_then(|id| {
            let focus = self.messages.get(&id)?.focus;
            stops.iter().position(|&stop| stop == (id, focus))
        });
        let next = match current {
            Some(at) if back => at.saturating_sub(1),
            Some(at) => (at + 1).min(stops.len() - 1),
            None => stops.len() - 1,
        };
        let (group, call) = stops[next];
        self.focus(group, call);
        self.reveal(group, call);
    }
    /// Walk only the loaded records, in conversation order. No new request,
    /// replay, index or copy of a result. Escape starts again at the newest.
    pub(in crate::ui) fn previous_result(&mut self) {
        let selected = self.selected.unwrap_or(u64::MAX);
        let found = self
            .messages
            .range(..=selected)
            .rev()
            .find_map(|(&group, m)| {
                let before = if group == selected {
                    match m.calls.as_slice() {
                        [only] => Some(only.id),
                        _ => m.focus,
                    }
                } else {
                    None
                };
                let end = before.map_or(m.calls.len(), |id| m.calls.partition_point(|c| c.id < id));
                m.calls[..end]
                    .iter()
                    .rposition(|call| {
                        Record::parse(&call.body)
                            .is_some_and(|r| matches!(r.status(), "completed" | "failed"))
                    })
                    .map(|index| (group, index))
            });
        let Some((group, index)) = found else {
            self.notice = format!(
                "No earlier result in view · {} search",
                self.keymap.hint("search")
            );
            return;
        };
        let m = self.messages.get_mut(&group).unwrap();
        m.open_group(true);
        m.calls[index].open = true;
        let call = (m.calls.len() > 1).then_some(m.calls[index].id);
        self.focus(group, call);
        let row = self.row(group, call);
        self.drafts.get_mut(&self.slot).unwrap().anchor = Some((group, row));
        self.keep = None;
        self.scroll = 0;
    }

    /// The row of a call under its group's heading, laid out at this width.
    pub(in crate::ui) fn row(&mut self, group: u64, call: Option<u64>) -> usize {
        let (cols, rich) = (self.pointer.w.saturating_sub(2), self.rich);
        let Some(message) = self.messages.get_mut(&group) else {
            return 0;
        };
        if message.cols != cols && cols > 0 {
            message.prepare(cols, rich);
        }
        call.map_or(0, |id| message.row_of(id))
    }
    fn reveal(&mut self, group: u64, call: Option<u64>) {
        let row = self.row(group, call);
        let shown = self.targets.iter().any(|&(first, last, id, skip)| {
            id == group && (first + row).saturating_sub(skip) <= last && row >= skip
        });
        if !shown {
            self.drafts.get_mut(&self.slot).unwrap().anchor = Some((group, row));
        }
    }
    /// A group kept its calls but lost the first of them to the host's
    /// limit. Whatever pointed at it follows it to its new place.
    pub(in crate::ui) fn follow(&mut self, (old, new, lost): (u64, u64, usize)) {
        let moved = |id: &mut u64| {
            if *id == old {
                *id = new;
            }
        };
        self.selected.iter_mut().for_each(moved);
        if let Some((id, _)) = &mut self.keep {
            moved(id);
        }
        if let Some(draft) = self.drafts.get_mut(&self.slot)
            && let Some((id, row)) = &mut draft.anchor
            && *id == old
        {
            (*id, *row) = (new, row.saturating_sub(lost));
        }
    }
    /// Open or close the selected group or call. With nothing selected,
    /// toggle the group headings without changing individual call choices.
    pub(in crate::ui) fn fold_key(&mut self) {
        let selected = self
            .selected
            .filter(|id| self.messages.get(id).is_some_and(Message::tool));
        let Some(group) = selected else {
            self.fold.groups = !self.fold.groups;
            for d in self.drafts.values_mut() {
                d.fold_exceptions.clear();
            }
            let open = !self.fold.groups;
            for m in self.messages.values_mut().filter(|m| m.tool()) {
                m.open_group(open);
            }
            return;
        };
        let call = self.messages[&group].focus;
        self.toggle(group, call);
    }
    pub(in crate::ui) fn toggle(&mut self, group: u64, call: Option<u64>) {
        let Some(message) = self.messages.get_mut(&group) else {
            return;
        };
        let opened = match call.and_then(|id| message.calls.iter_mut().find(|c| c.id == id)) {
            Some(target) => {
                target.open = !target.open;
                target.open
            }
            None => {
                message.open_group(message.folded);
                !message.folded
            }
        };
        message.cols = 0;
        self.keep = opened.then_some((group, call));
    }
    /// Leave the selection without changing what is open.
    pub(in crate::ui) fn unfocus(&mut self) {
        if let Some(message) = self
            .selected
            .take()
            .and_then(|id| self.messages.get_mut(&id))
            && message.focus.take().is_some()
        {
            message.cols = 0;
        }
    }
    /// Remember what differs from the pane's setting across a slot change.
    pub(in crate::ui) fn park(&mut self) {
        let Some(draft) = self.drafts.get_mut(&self.slot) else {
            return;
        };
        draft.fold_exceptions.clear();
        draft.open_calls.clear();
        for (&id, message) in self.messages.iter().filter(|(_, m)| m.tool()) {
            if message.folded != self.fold.groups {
                draft.fold_exceptions.push(id);
            }
            draft.open_calls.extend(
                message
                    .calls
                    .iter()
                    .filter(|c| c.open == self.fold.calls)
                    .map(|c| c.id),
            );
        }
    }
}
