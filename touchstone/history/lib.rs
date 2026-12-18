//! History owns revision lookup and the exact bytes read from storage.
#![forbid(unsafe_code)]

use touchstone::Source;

/// Already retrieved by the caller. The repository reader must establish
/// provenance before constructing this view.
#[derive(Debug)]
pub struct Snapshot<'a> {
    pub revision: &'a str,
    pub path: &'a str,
    pub body: &'a str,
}

impl<'a> Snapshot<'a> {
    /// Never substitute a newer body or round a selection to a character boundary.
    #[must_use]
    pub fn select(&self, source: &Source<'_>) -> Option<&'a str> {
        if self.revision != source.revision || self.path != source.path {
            return None;
        }
        source
            .bytes
            .as_ref()
            .map_or(Some(self.body), |range| self.body.get(range.clone()))
    }
}
