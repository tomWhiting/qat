//! Paint a visible viewport and its chrome.
use super::*;
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "bounded draft, visible rows and labels"
)]
impl View {
    pub(super) fn paint(
        &mut self,
        mut rows: impl RowSink,
        size: Size,
        focus: bool,
    ) -> io::Result<()> {
        self.targets.clear();
        let h = size.rows.max(1);
        let w = size.cols.clamp(1, 1024);
        let old_skip = self.pointer.skip;
        if self.pointer.w != w {
            self.selection.expire();
        }
        self.cursor = None;
        self.pointer = pointer::Frame {
            w,
            h,
            ..Default::default()
        };

        if h < 6 || w < 20 {
            field(&mut rows, 0, w, GOLD, "Resize terminal")?
        } else if self.help {
            for (i, line) in HELP.iter().take(h).enumerate() {
                field(
                    &mut rows,
                    i,
                    w,
                    if i == 0 { TEAL } else { RESET },
                    &self.keymap.help(line),
                )?;
            }
        } else if let Some((id, offset)) = self.details {
            self.draw_details(&mut rows, id, offset, w, h)?;
        } else if self.find.is_some() {
            self.paint_search(&mut rows, w, h, focus)?;
        } else if !self.hits.is_empty() {
            self.render_hit(&mut rows, w, h)?;
        } else if let Some(p) = &mut self.picker {
            p.draw(&self.meta, &self.drafts, &mut rows, w, h, self.activity)?;
        } else if self.draw_review(&mut rows, w, h, focus)? {
            return Ok(());
        } else {
            let d = self.drafts.get_mut(&self.slot).unwrap();
            if focus
                && d.anchor.is_none()
                && self.scroll >= 0
                && self.find.is_none()
                && self.reply.is_none()
            {
                let current = &mut self.meta[self.slot - 1];
                current.read = current.revision;
            }
            let m = &self.meta[self.slot - 1];
            let agent = m.recipient(&self.default_agent);
            let observing = matches!(m.state.as_str(), "following" | "ended");
            let accent = identity::accent(self.slot);
            let bars = chrome::Bars {
                toolbar: &self.keymap.toolbar(),
                meta: &self.meta,
                slot: self.slot,
                agent,
                who: &self.who,
                status: &self.status.line,
                demo: self.demo,
                auto: d.auto,
                voice: self.voice,
                activity: self.activity,
                online: self.offline.is_empty(),
                focus,
                interactive: self.find.is_none() && self.reply.is_none(),
            };
            self.pointer.chrome.1 = self.hover;
            bars.paint(&mut rows, 0, w, &mut self.pointer.chrome)?;
            let replying = self.reply.is_some();
            let stale = self
                .reply
                .as_ref()
                .is_some_and(|r| r.token != self.question || self.question == "0");
            let stashed = d.stash_len();
            let menu = self.menu.visible(d, focus && !replying);
            let active = self.reply.as_mut().map_or(d, |r| &mut r.editor);
            let mut anchor = active.anchor;
            let editor = &mut *active;
            let selected_draft = self.selection.draft(&editor.text);
            editor.text.push(b' ');
            let (mut draft, range) = message::editable(
                &editor.text,
                w - 3,
                selected_draft
                    .clone()
                    .unwrap_or(editor.caret..editor.caret + 1),
                self.rich,
                &mut self.styled_draft,
            );
            let (caret_row, caret_col) = Draft::cursor(&draft, range.start, w - 3);
            let dh = draft.count().min((h / 3).clamp(1, 6));
            let skip = if self.selection.dragging() || selected_draft.is_some() {
                old_skip.min(draft.count() - dh)
            } else {
                (caret_row + 1).saturating_sub(dh)
            };
            if selected_draft.is_some() {
                draft.select(range);
            } else if focus && (skip..skip + dh).contains(&caret_row) {
                self.cursor = Some((h - dh + caret_row - skip, 4 + caret_col));
            }
            self.pointer.first = h - dh;
            self.pointer.skip = skip;
            let visible = h - 3 - dh;
            let menu_height = menu.height(visible);
            let visible = visible - menu_height;
            self.page_rows = visible;
            if visible == 0 {
                // Only the menu fits above the composer.
            } else if self.messages.is_empty() {
                field(
                    &mut rows,
                    2.min(visible),
                    w,
                    DIM,
                    if observing {
                        "   Read only · waiting for recorded messages"
                    } else {
                        "   Write a message to begin.  Ctrl-W c for commands."
                    },
                )?;
            } else {
                let mut page =
                    window::Page::new(&mut self.messages, w - 2, self.rich, &mut self.trace);
                let (first, offset, following) = page.locate(anchor, self.scroll, visible);
                anchor = (!following).then_some((first, offset));
                {
                    let mut row = 1;
                    for (&id, msg) in self.messages.range(first..) {
                        let start = row;
                        let skip = if id == first { offset } else { 0 };
                        if skip == 0 {
                            let style = match msg.kind.as_str() {
                                "you" => BLUE,
                                "agent" => accent,
                                "error" | "request" => GOLD,
                                _ => DIM,
                            };
                            let marker = if self.selected == Some(id) {
                                "›"
                            } else {
                                " "
                            };
                            let speaker = match msg.kind.as_str() {
                                "you" => &self.who,
                                "agent" => agent,
                                _ => &msg.kind,
                            };
                            let clock = identity::clock(msg.observed, self.offset);
                            let heading = if msg.folded {
                                format!(
                                    "{marker} ▸ {speaker}  {clock}  folded  {}",
                                    msg.body.lines().next().unwrap_or("")
                                )
                            } else {
                                let icon = if msg.tool() { " ▾" } else { "" };
                                format!("{marker} {speaker}{icon}  {clock}")
                            };
                            field(&mut rows, row, w, style, &heading)?;
                            row += 1;
                        }
                        if msg.folded || row > visible {
                            self.targets.push((start + 1, row, id, skip));
                            if row > visible {
                                break;
                            }
                            continue;
                        }
                        let off = skip.saturating_sub(1);
                        if off < msg.height {
                            row += self.selection.line(id, msg).paint_rows(
                                &mut Indent(&mut rows, b"  "),
                                off,
                                row,
                                (visible + 1 - row).min(msg.height - off),
                            )?;
                        }
                        self.targets.push((start + 1, row, id, skip));
                        row += 1;
                        if row > visible {
                            break;
                        }
                    }
                }
            }
            menu.draw(&mut rows, w, visible + 1, menu_height)?;
            self.scroll = 0;
            let status = if !self.offline.is_empty() {
                self.offline.clone()
            } else if !self.notice.is_empty() {
                self.notice.clone()
            } else if stale {
                "Request closed · Esc back".into()
            } else if replying {
                format!("Request {} waiting", self.question)
            } else if let Some(j) = self.jobs.last() {
                j.label().into()
            } else if editor.overflow {
                "Draft too large · Ctrl-U to clear".into()
            } else if self.question != "0" {
                format!("Request {} waiting · Ctrl-G review", self.question)
            } else if anchor.is_some() {
                "Reading history · End to follow".into()
            } else if self.clipped {
                "Recent items only · older entries evicted".into()
            } else if m.thread.is_empty() {
                "New conversation".into()
            } else {
                m.usage.clone()
            };
            let status = if let Some((slot, label)) = self.mic {
                if self.notice.is_empty() {
                    format!("Mic #{slot} · {label}")
                } else {
                    format!("Mic #{slot} · {status}")
                }
            } else {
                status
            };
            let status = if stashed > 0 {
                format!("{stashed} stashed  {status}")
            } else {
                status
            };
            let status = if self.trace.active() {
                format!("● REC  {status}")
            } else {
                status
            };
            field(
                &mut rows,
                h - dh - 2,
                w,
                if !self.notice.is_empty() || self.question != "0" {
                    GOLD
                } else if focus {
                    accent
                } else {
                    DIM
                },
                &{
                    let target = if observing {
                        format!("  Read only · {agent}")
                    } else if replying {
                        format!("  Reply #{0} {agent}", self.slot)
                    } else if w < 45 {
                        format!(" #{} {agent}", self.slot)
                    } else {
                        format!("  Message {agent}  · #{}", self.slot)
                    };
                    let target = if !observing && !status.is_empty() && target.len() > w / 2 {
                        let mut label = Vec::new();
                        cell(
                            &mut label,
                            format!(" #{} {agent}", self.slot).as_bytes(),
                            w / 2,
                            false,
                        )?;
                        String::from_utf8(label).map_err(io::Error::other)?
                    } else {
                        target
                    };
                    let target = if !observing && !self.demo && !replying {
                        let project = self
                            .endpoint
                            .cwd
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("/");
                        let provider = self.provider.split_whitespace().next().unwrap_or("");
                        if w >= 76 && status.len() < 32 {
                            format!("{target}  · {provider} · {:.18}", wire::label(project))
                        } else if w >= 44 {
                            format!("{target} · {provider}")
                        } else {
                            target
                        }
                    } else {
                        target
                    };
                    if status.is_empty() {
                        target
                    } else {
                        format!("{target}  ─  {status}")
                    }
                },
            )?;
            draft.paint_rows(
                &mut Indent(
                    &mut rows,
                    if focus {
                        " ▌ ".as_bytes()
                    } else {
                        " │ ".as_bytes()
                    },
                ),
                skip,
                h - 1 - dh,
                dh,
            )?;
            editor.text.pop();
            active.anchor = anchor;
            self.pointer.bar = if !focus {
                "  F7 focus   F6 layout"
            } else if replying {
                "  Esc cancel reply   ·   Your message draft is separate"
            } else {
                ""
            };
            if self.pointer.bar.is_empty() {
                bars.paint(&mut rows, h - 1, w, &mut self.pointer.chrome)?;
            } else {
                field(&mut rows, h - 1, w, DIM, self.pointer.bar)?;
            }
        }
        Ok(())
    }
}
