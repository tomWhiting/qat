//! Explicit Mac output source. This path never opens a microphone. Each frame
//! is a sample count (u32 LE) and mono float32 LE at 48 kHz. Zero means Stop.
use super::*;
use std::time::SystemTime;
use voicecore::audio::{BandLimited, SampleRate};

pub(super) fn run(backend: Backend, input: impl Read + Send + 'static) -> io::Result<()> {
    let (stop, request) = mpsc::sync_channel(1);
    let (send, queue) = mpsc::sync_channel(64);
    std::thread::Builder::new()
        .name("output-input".into())
        .spawn(move || {
            let mut input = input;
            let mut count = [0; 4];
            while input.read_exact(&mut count).is_ok() {
                let samples = u32::from_le_bytes(count) as usize;
                if samples == u32::MAX as usize {
                    let Ok(names) = selection(&mut input) else {
                        return;
                    };
                    if stop.send(Some(names)).is_err() {
                        return;
                    }
                    continue;
                }
                if samples == 0 {
                    let _ = stop.send(None);
                    return;
                }
                if samples > 8192 {
                    return;
                }
                let mut frame = vec![0; samples * 4];
                if input.read_exact(&mut frame).is_err() || send.send(frame).is_err() {
                    return;
                }
            }
        })?;
    let mut converter = BandLimited::new(SampleRate(48_000), SampleRate::DECODE)
        .map_err(|_| io::ErrorKind::InvalidInput)?;
    let mut pcm = Vec::new();
    let mut source = Vec::new();
    dictate(
        request,
        backend,
        CaptureMode::Rolling,
        || {
            emit("device", "Mac audio", "", 0).map_err(|err| err.to_string())?;
            Ok(())
        },
        |_, history| {
            pcm.clear();
            for _ in 0..64 {
                let Ok(block) = queue.try_recv() else { break };
                source.clear();
                for &sample in block.as_chunks::<4>().0 {
                    let value = f32::from_le_bytes(sample);
                    if !value.is_finite() {
                        return Err("Invalid Mac audio".into());
                    }
                    source.push(value.clamp(-1., 1.));
                }
                converter.process_into(&source, &mut pcm);
            }
            if !pcm.is_empty() {
                history.push(&pcm, Instant::now(), SystemTime::now());
            }
            Ok(())
        },
        emit,
    )
}
