//! Visit one validated container. The table stays allocated and inactive,
//! retaining its schema, filter and exact column, including duplicate names.
use super::{Hit, Pager, Place};
use crate::pager::expand::Expansion;
use std::io::{self, Write};

pub(super) struct Origin {
    top: Place,
    hit: Option<Hit>,
    end: Option<Place>,
}

impl Pager {
    pub(in crate::pager) fn inspecting(&self) -> bool {
        self.records.as_ref().is_some_and(|v| v.return_to.is_some())
    }

    pub(super) fn can_inspect(&self) -> bool {
        self.records.as_ref().is_some_and(|v| {
            v.active && !v.busy && !self.search.active() && self.inputs.docs[v.file].pipe.is_none()
        })
    }

    pub(in crate::pager) fn inspection_status(&self, out: &mut impl Write) -> io::Result<()> {
        let hit = self.scratch.hit.expect("expanded cell");
        let keys = self.search.keys;
        write!(
            out,
            "expanded cell {}..{}  ^K or {} table  {} numbers",
            hit.start,
            hit.end,
            char::from(keys.table),
            char::from(keys.toggle),
        )
    }

    pub(in crate::pager) const fn resume_table(&mut self) {
        let view = self.records.as_mut().expect("suspended table");
        let saved = view.return_to.take().expect("cell origin");
        self.top = saved.top;
        self.end_origin = saved.end;
        self.scratch.hit = saved.hit;
        self.scratch.cell = None;
        self.scratch.expansion = None;
        view.active = true;
        // The viewport may have grown while the table was suspended.
        view.busy = true;
    }

    /// Recheck the column's basis even before the first visit. After a
    /// rewrite neither the original LF nor filter membership is assured.
    pub(in crate::pager) fn check_cell(&mut self) -> io::Result<bool> {
        let view = self.records.as_ref().expect("selected table");
        if self.inputs.docs[view.file].pages.verify_replay()? == view.generation {
            return Ok(true);
        }
        let column = view.column;
        if self.inspecting() {
            self.resume_table();
        }
        self.invalidate_selection();
        self.end_origin = None;
        self.search.cancel();
        self.restore_record(column, true)?;
        self.records.as_mut().expect("active table").changed = true;
        Ok(false)
    }

    pub(in crate::pager) fn toggle_cell(&mut self) -> io::Result<bool> {
        if self.inspecting() {
            if self.check_cell()? {
                self.resume_table();
            }
            return Ok(true);
        }
        if !self.can_inspect() {
            return Ok(false);
        }
        if !self.check_cell()? {
            return Ok(true);
        }
        let view = self.records.as_mut().expect("active table");
        let Some(span) = view.rows.first().and_then(|row| row.selected(view.column)) else {
            return Ok(false);
        };
        let pages = &mut self.inputs.docs[view.file].pages;
        if !matches!(pages.window(span.start)?.first(), Some(b'{' | b'[')) {
            return Ok(false);
        }
        let at = pages.containing(span.start)?;
        let hit = Hit {
            file: view.file,
            start: span.start,
            end: span.end,
        };
        view.return_to = Some(Origin {
            top: self.top,
            hit: self.scratch.hit,
            end: self.end_origin.take(),
        });
        view.changed = false;
        view.active = false;
        self.top.byte = at;
        self.top.anchor = 0;
        self.scratch.hit = Some(hit);
        // Focus its first wrapped row on entry. Scrolling releases this
        // anchor but leaves the expansion's source range intact.
        self.scratch.cell = Some(hit);
        self.scratch.expansion = Some(Expansion::default());
        Ok(true)
    }
}
