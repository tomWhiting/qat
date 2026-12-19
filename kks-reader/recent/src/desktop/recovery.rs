//! Explicit retry. Input is a read-only file descriptor, never a control
//! stream. No byte from a recording can select a capture device.
use std::fs::File;
use std::os::fd::AsFd;
use std::time::SystemTime;

use super::*;
use voicecore::ears::transcribe::Substitutions;

const FRAME: u64 = RATE * 2;
const MAX_BYTES: u64 = FRAME * 3600;

pub fn recover() -> io::Result<()> {
    let mut source = File::from(io::stdin().as_fd().try_clone_to_owned()?);
    let result = restore(&mut source, |history| {
        let backend = Backend::configured()?;
        if backend == Backend::Offline {
            return Err(io::Error::other("Select a Voicecore listener"));
        }
        recognise(backend, history)
    });
    match result {
        Ok(text) => emit("final", &text, "", 0),
        Err(error) => emit("error", &error.to_string(), "", 0),
    }
}

fn restore(
    source: &mut File,
    read: impl FnMut(&mut History) -> io::Result<String>,
) -> io::Result<String> {
    let meta = source.metadata()?;
    if !meta.is_file() {
        return Err(io::Error::other("Expected a recovery file"));
    }
    decode(source, meta.len(), meta.modified()?, read)
}

fn decode(
    mut source: impl Read,
    bytes: u64,
    modified: SystemTime,
    mut read: impl FnMut(&mut History) -> io::Result<String>,
) -> io::Result<String> {
    if !(8 + FRAME / 10..=8 + MAX_BYTES).contains(&bytes) || bytes % 2 != 0 {
        return Err(io::Error::other("Invalid recovery audio length"));
    }
    let mut header = [0; 4];
    source.read_exact(&mut header)?;
    if &header != b"KKS1" {
        return Err(io::Error::other("Invalid recovery audio"));
    }
    source.read_exact(&mut header)?;
    let minutes = i32::from_le_bytes(header);
    let mut left = bytes - 8;
    let mut transcript = String::new();
    while left > 0 {
        if minutes != -1
            && (!(1..=60).contains(&minutes)
                || modified
                    .elapsed()
                    .map_or(true, |elapsed| elapsed.as_secs() >= minutes as u64 * 60))
        {
            return Err(io::Error::other("Recovery audio expired"));
        }
        let size = next_window(left);
        let mut history = History::new(4);
        let mut block = [0u8; 8192];
        let mut remaining = size;
        while remaining > 0 {
            let n = remaining.min(block.len() as u64) as usize;
            source.read_exact(&mut block[..n])?;
            let decoded: Vec<_> = block[..n]
                .chunks_exact(2)
                .map(|p| f32::from(i16::from_le_bytes([p[0], p[1]])) / 32767.0)
                .collect();
            history.push(&decoded, Instant::now(), SystemTime::now());
            remaining -= n as u64;
        }
        let words = read(&mut history)?;
        if !words.trim().is_empty() {
            if !transcript.is_empty() {
                transcript.push(' ');
            }
            transcript.push_str(&words);
        }
        if transcript.len() > 512 * 1024 {
            return Err(io::Error::other("Dictation text limit reached"));
        }
        left -= size;
    }
    if transcript.is_empty() {
        return Err(io::Error::other("No speech recognised"));
    }
    Ok(transcript)
}

// Keep any sub-100ms tail with the preceding window. The realtime worker
// accepts up to 180 seconds per item, and needs at least 100 ms to commit.
fn next_window(left: u64) -> u64 {
    let limit = FRAME * 120;
    if left < limit + FRAME / 10 {
        left
    } else {
        limit
    }
}

fn recognise(backend: Backend, history: &mut History) -> io::Result<String> {
    let mut live = Live::desktop(backend, 0, false, true)?;
    let mut item = Item::new(0);
    item.end = history.end;
    let rules = Substitutions::default();
    let started = Instant::now();
    while !item.done {
        let remaining = Duration::from_secs(180)
            .checked_sub(started.elapsed())
            .ok_or(io::ErrorKind::TimedOut)?;
        live.feed(history, false).map_err(io::Error::other)?;
        // Wait for a pending send slot only while audio remains to be sent.
        let wait = if live.ready && !live.sealed {
            remaining.min(Duration::from_millis(40))
        } else {
            remaining
        };
        match live.events.recv_timeout(wait) {
            Ok(Ok(Event::Ready(_))) => live.ready = true,
            Ok(Ok(Event::Message(event))) if event.get("type").and_then(|t|t.str()) == Some("kks.channels") => continue,
            Ok(Ok(Event::Message(event))) => item
                .accept(&event, live.sealed, &mut history.words, &rules)
                .map_err(io::Error::other)?,
            Ok(Err(error)) => return Err(error),
            Err(mpsc::RecvTimeoutError::Timeout) => (),
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err(io::Error::other("Voicecore disconnected"));
            }
        }
    }
    Ok(item.raw)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retry_feeds_every_saved_sample_and_joins_items() {
        let mut input = b"KKS1".to_vec();
        input.extend(15_i32.to_le_bytes());
        let samples = 120 * RATE + RATE / 10;
        for n in 0..samples {
            input.extend(((n % 32767) as i16 - 16000).to_le_bytes());
        }
        let mut next = 0;
        let result = decode(
            input.as_slice(),
            input.len() as u64,
            SystemTime::now(),
            |h| {
                let first = next == 0;
                for value in h.range(0..h.end) {
                    assert_eq!(value, ((next % 32767) as i16) - 16000);
                    next += 1;
                }
                Ok(if first { "first" } else { "second" }.into())
            },
        )
        .unwrap();
        assert_eq!(next, samples);
        assert_eq!(result, "first second");
    }

    #[test]
    fn retry_refuses_expired_and_malformed_before_decode() {
        let mut input = b"KKS1".to_vec();
        input.extend(1_i32.to_le_bytes());
        input.resize(3208, 0);
        let now = SystemTime::now();
        let reject = |source: &[u8], size, modified| {
            assert!(decode(source, size, modified, |_| panic!("unexpected recognition")).is_err());
        };
        reject(&input, 3208, now - Duration::from_secs(61));
        reject(&input, 3208, now + Duration::from_secs(60));
        reject(&input, MAX_BYTES + 10, now);
        reject(&input, 3207, now);
        reject(&input, 3206, now);
        reject(&input[..3206], 3208, now);
        input[0] = b'm';
        reject(&input, 3208, now);
    }

    #[test]
    fn every_retry_window_can_commit() {
        for bytes in [
            FRAME / 10,
            FRAME * 120,
            FRAME * 120 + 2,
            FRAME * 120 + FRAME / 10,
            MAX_BYTES,
        ] {
            let mut left = bytes;
            while left > 0 {
                let count = next_window(left);
                assert!((FRAME / 10..=FRAME * 180).contains(&count));
                assert_eq!(count % 2, 0);
                left -= count;
            }
        }
    }
}
