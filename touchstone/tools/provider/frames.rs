//! Drain provider stdout while the first request is written.
use crate::{Result, bad};
use std::{
    io::{BufRead, BufReader},
    process::ChildStdout,
    sync::mpsc::{self, Receiver},
    thread,
};

pub(super) struct Frames(Receiver<Result<String>>);

impl Frames {
    // One frame in flight.
    pub(super) fn read(stdout: ChildStdout) -> Self {
        let (tx, rx) = mpsc::sync_channel(0);
        thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            loop {
                let mut line = String::new();
                let read = reader.read_line(&mut line);
                if let Err(e) = read {
                    let _ = tx.send(Err(e));
                    break;
                }
                if line.is_empty() {
                    break;
                }
                if !line.ends_with('\n') {
                    let _ = tx.send(Err(bad("incomplete provider frame")));
                    break;
                }
                if tx.send(Ok(line)).is_err() {
                    break;
                }
            }
        });
        Self(rx)
    }

    pub(super) fn next(&self) -> Result<Option<String>> {
        self.0.recv().ok().transpose()
    }
}
