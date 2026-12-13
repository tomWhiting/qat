// Appended to the private JSON value module in a scratch build only.
// The entry cursor points at the beginning of a validated array element
// (possibly at whitespace). A declined probe leaves it untouched.
impl<'a> Children<'a> {
    pub fn window(&self) -> &'a [u8] {
        let tail = &self.parent.raw[self.cursor..];
        &tail[..tail.len().min(CHECKPOINT_BYTES)]
    }

    // The caller identified a whole compact object in this window.
    // A nonempty projection is a complete value relative to its opening brace.
    pub fn commit_object(&mut self, len: usize, start: usize, end: usize) -> Option<Value<'a>> {
        let w = self.window();
        assert!(len >= 2 && len < w.len() && w[0] == b'{' && w[len - 1] == b'}');
        let comma = match w[len] {
            b',' => 1,
            b']' => 0,
            _ => panic!("probe crossed array boundary"),
        };
        let base = self.cursor;
        self.cursor += len + comma;
        if end == 0 {
            assert_eq!(start, 0);
            return None;
        }
        assert!(0 < start && start < end && end < len);
        Some(self.parent.part(base + start..base + end))
    }
}
