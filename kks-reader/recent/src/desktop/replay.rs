//! Synthetic speech only. No device is constructed.
use super::*;
use std::{cell::Cell, time::SystemTime};

#[test]
#[ignore = "needs a local Voicecore session and the generated garden phrase"]
fn garden() {
    replay(Backend::Local, true, 1);
}

#[test]
#[ignore = "needs a Rocket Fish relay and the generated garden phrase"]
fn garden_remote() {
    replay(Backend::Remote, true, 1);
}

#[test]
#[ignore = "generated speech on the local listener"]
fn field() { replay(Backend::Local, false, 1); }

#[test]
#[ignore = "generated speech across a real rolling item change"]
fn rotation() { replay(Backend::Local, true, 6); }

pub(super) fn garden_bytes() -> Vec<u8> {
    let file = std::env::var_os("KKS_GARDEN_WAV").expect("set KKS_GARDEN_WAV to the generated phrase");
    std::fs::read(file).unwrap()
}

fn replay(backend: Backend, rolling: bool, repeats: usize) {
    let full = std::env::var_os("KKS_VOICE_CHANNELS").is_none();
    let mut channels = std::collections::BTreeSet::new();
    let mut samples = 0;
    let mut heard = false;
    let mut settled = 0;
    let mut assembled = String::new();
    let mut count = 0;
    assert!(std::env::var_os("KKS_CONSENTED_VOICES").is_none());
    let bytes = garden_bytes();
    assert_eq!(&bytes[8..12], b"WAVE");
    assert_eq!(&bytes[22..28], &[1, 0, 128, 62, 0, 0]);
    assert_eq!(&bytes[34..36], &[16, 0]);
    let mut pos = 12;
    while &bytes[pos..pos+4] != b"data" {
        let size = u32::from_le_bytes(bytes[pos+4..pos+8].try_into().unwrap()) as usize;
        pos += 8 + size.next_multiple_of(2);
    }
    let pcm = bytes[pos+8..].repeat(repeats);
    assert!(pcm.len() >= 128000);
    let (stop, control) = mpsc::sync_channel(1);
    let started = Instant::now();
    let mut first = None;
    let forward = std::env::var_os("KKS_REPLAY_EVENTS").is_some();
    let mut final_text = None;
    let stop_ms = Cell::new(None);
    dictate(control, backend, if rolling { CaptureMode::Rolling } else { CaptureMode::Dictation }, || Ok(0_usize), |offset, history| {
        let end = (*offset + 1280).min(pcm.len());
        if end > *offset {
            let block: Vec<_> = pcm[*offset..end].chunks_exact(2)
                .map(|p| f32::from(i16::from_le_bytes([p[0],p[1]])) / 32768.).collect();
            history.push(&block, Instant::now(), SystemTime::now());
            *offset = end;
            if end == pcm.len() {
                stop_ms.set(Some(started.elapsed().as_millis()));
                stop.send(None).unwrap();
            }
        }
        Ok(())
    }, |kind, text, raw, level| {
        let ms = started.elapsed().as_millis();
        if forward {
            // Synthetic source only. Exercise the desktop JSON pipe unchanged.
            emit(kind, text, raw, level)?;
            if kind == "draft" { eprintln!("draft at {ms} ms ({} bytes)", raw.len()); }
        }
        match kind {
            "listening" => {
                assert!(!heard && level > 0 && (!rolling || samples > 0), "listening without samples");
                heard = true;
            }
            "pcm" => {
                assert_eq!(level, samples);
                let pad = text.bytes().rev().take_while(|&b| b == b'=').count();
                samples += ((text.len()/4*3 - pad)/2) as u64;
            }
            "signal" => { channels.insert(raw.to_owned()); }
            "segment" => {
                assert!(level > settled);
                settled = level;
                count += 1;
                assembled = join(&assembled, raw);
            }
            "draft" if !raw.is_empty() => { first.get_or_insert(ms); }
            "final" => {
                assert!(final_text.is_none());
                let stopped = stop_ms.get().expect("final before stop");
                println!("first draft {first:?} ms, stop {stopped} ms, final {ms} ms: {raw}");
                final_text = Some(raw.to_lowercase());
            }
            _ => {}
        }
        Ok(())
    }).unwrap();
    println!("channels {channels:?}");
    assert!(heard);
    assert_eq!(samples as usize * 2, if rolling { pcm.len() } else { 0 });
    assert_eq!(settled as usize * 2, pcm.len());
    assert_eq!(count, if repeats == 1 { 1 } else { 2 });
    if full { assert!(channels.contains("words") && channels.contains("activity")); }
    let last = final_text.expect("No final");
    let words = assembled.to_lowercase();
    if !rolling { assert_eq!(last, words); }
    for expected in ["bicycle", "garden", "umbrella", "station"] {
        assert!(words.contains(expected), "{expected} absent");
    }
}

#[test]
#[ignore = "synthetic inputs, serial access to one local Voicecore slot"]
fn edges() {
    #[derive(Debug, PartialEq, Clone, Copy)]
    enum Case { NoFrames, Refused, Unplugged, Early, Muted, Cancel }
    use Case::*;
    struct Guard<'a>(&'a Cell<usize>);
    impl Drop for Guard<'_> {
        fn drop(&mut self) { self.0.set(self.0.get() + 1); }
    }
    assert!(std::env::var_os("KKS_CONSENTED_VOICES").is_none());
    for case in [NoFrames, Refused, Unplugged, Muted, Cancel].into_iter()
        .chain([Early, Cancel, Early, Unplugged].into_iter().cycle().take(20)) {
        let (stop, control) = mpsc::sync_channel(1);
        let mut lease = Some(stop);
        let drops = Cell::new(0);
        let mut ticks = 0;
        let mut seen = Vec::new();
        let result = dictate(control, Backend::Local, CaptureMode::Rolling, || {
            if case == Refused { Err("Device refused".into()) }
            else { Ok(Guard(&drops)) }
        }, |_, h| {
            ticks += 1;
            match (case, ticks) {
                (Unplugged, 2) => return Err("Input disconnected".into()),
                (Early, 1) => lease.take().unwrap().send(None).unwrap(),
                (Cancel, 1) => drop(lease.take()),
                (Muted, 85) => drop(lease.take()),
                (NoFrames, _) | (Early, _) => return Ok(()),
                _ => (),
            }
            let n = if case == Muted { 640 } else { 128 };
            let value = if case == Muted && ticks <= 78 { 0.0 } else { 0.2 };
            h.push(&vec![value; n], Instant::now(), SystemTime::now());
            Ok(())
        }, |kind, _, _, level| {
            seen.push((kind.to_string(), level));
            Ok(())
        });
        assert_eq!(drops.get(), usize::from(case != Refused), "{case:?} {result:?}");
        let how_many = |kind| seen.iter().filter(|(s,_)| s == kind).count();
        assert_eq!(how_many("listening"), usize::from(!matches!(case, NoFrames | Refused)));
        assert_eq!(how_many("final"), usize::from(case == Early));
        match case {
            NoFrames => assert!(result.unwrap_err().to_string().contains("No audio arrived")),
            Refused => assert_eq!(result.unwrap_err().to_string(), "Device refused"),
            Unplugged => assert_eq!(result.unwrap_err().to_string(), "Input disconnected"),
            Muted => {
                result.unwrap();
                assert_eq!(seen.iter().filter(|(s,_)| s == "muted").map(|x| x.1).collect::<Vec<_>>(), [1, 0]);
            }
            _ => result.unwrap(),
        }
        println!("ok {case:?}");
    }
}

#[test]
#[ignore = "private loopback fixture in research/dictation-admission.mjs --word-test"]
fn word_test() {
    assert_eq!(std::env::var("KKS_WORD_FIXTURE").as_deref(), Ok("1"));
    assert!(std::env::var_os("KKS_VOICE_PORT").is_some());
    let (stop, control) = mpsc::sync_channel(1);
    let mut drafts = Vec::new();
    let mut timed = false;
    let mut settled = String::new();
    let started = Instant::now();
    dictate(
        control,
        Backend::Local,
        CaptureMode::WordTest,
        || Ok(()),
        |_, history| {
            assert!(started.elapsed() < Duration::from_secs(6), "draft never arrived");
            history.push(&[0.05; 640], Instant::now(), SystemTime::now());
            Ok(())
        },
        |kind, _, raw, _| {
            match kind {
                "pcm" => panic!("unexpected audio export in word test"),
                "signal" => { assert_eq!(raw,"words"); timed = true; }
                "draft" => {
                    drafts.push(raw.to_owned());
                    if drafts.len() == 2 { stop.send(None).unwrap(); }
                }
                "final" => settled = raw.to_owned(),
                _ => {}
            }
            Ok(())
        },
    ).unwrap();
    assert!(timed);
    assert_eq!(drafts, ["Ferry", "Ferry at noon"]);
    assert_eq!(settled, "Ferry at noon.");
}

#[test]
#[ignore = "generated foreground samples on research/dictation-admission.mjs --overrun-test"]
fn live_overrun() {
    assert_eq!(std::env::var("KKS_OVERRUN_FIXTURE").as_deref(), Ok("1"));
    assert!(std::env::var_os("KKS_VOICE_PORT").is_some());
    let (stop, control) = mpsc::sync_channel(1);
    let opens = Cell::new(0);
    let mut blocks = 0;
    let mut retries = 0;
    let mut finals = Vec::new();
    let mut recovered = 0;
    dictate(
        control,
        Backend::Local,
        CaptureMode::Dictation,
        || {
            opens.set(opens.get() + 1);
            Ok(())
        },
        |_, history| {
            if blocks < 15 {
                blocks += 1;
                history.push(&[blocks as f32 / 32.0; 1600], Instant::now(), SystemTime::now());
                if blocks == 15 {
                    stop.send(None).unwrap();
                }
            }
            Ok(())
        },
        |kind, _, raw, at| {
            match kind {
                "retry" => {
                    assert_eq!(at, 0);
                    assert!((1..15).contains(&recovered));
                    retries += 1;
                }
                "pcm" => {
                    assert_eq!(at, recovered * 1600);
                    recovered += 1;
                }
                "final" => finals.push(raw.to_owned()),
                _ => {}
            }
            Ok(())
        },
    ).unwrap();
    assert_eq!((opens.get(), retries, recovered), (1, 1, 15));
    assert_eq!(finals, ["Ferry"]);
}
