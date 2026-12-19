//! One text-only RPC per assignment. No parent turn, transcript or tool state.
use super::*;
use crate::model::PROMPT;

pub(super) const METHOD: &str = "thread/sampleText";
const RECENT: usize = 64;

#[expect(
    clippy::disallowed_types,
    reason = "only the IDs and final sender for up to eight private calls"
)]
pub(super) struct Sample {
    thread: String,
    assignment: String,
    reply: crate::model::SampleReply,
    cancel_sent: bool,
    expires: Instant,
}

#[expect(
    clippy::disallowed_types,
    reason = "bounded IDs and counts only, no prompt or result"
)]
pub(super) struct Receipt {
    thread: String,
    assignment: String,
    details: String,
}

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "one short receipt and a final reply within the RPC frame limit"
)]
impl Sample {
    pub(super) fn finish(self, id: u64, frame: Option<rpc::Frame<'_>>) -> Receipt {
        let mut details = format!("request {id}");
        if let Some(frame) = frame {
            let mut usage = String::new();
            let outcome = result(frame, &mut usage);
            let timely = self.expires > Instant::now();
            if timely {
                details.push_str(match &outcome {
                    Ok(_) => " · completed",
                    Err(reason) if reason == "cancelled" => " · cancelled",
                    Err(_) => " · failed",
                });
            } else {
                details.push_str(" · unknown");
            }
            details.push_str(&usage);
            if timely {
                let _ = self.reply.try_send((outcome, details.clone()));
            }
        } else {
            details.push_str(" · unknown");
        }
        Receipt {
            thread: self.thread,
            assignment: self.assignment,
            details,
        }
    }
}

#[expect(
    clippy::disallowed_types,
    reason = "one final sample or diagnostic within the RPC frame budget"
)]
fn result(frame: rpc::Frame<'_>, usage: &mut String) -> Result<String, String> {
    let body = harness_wire::object(harness_wire::token(frame.body))?;
    if frame.kind == FrameKind::Error {
        return Err(match body.text("message").as_str() {
            "sample canceled" => "cancelled".into(),
            "" | "cancelled" => "Codex text sample failed".into(),
            message => message.into(),
        });
    }
    let raw = body.text("responseId");
    let response = crate::wire::token(&raw);
    let identified =
        body.get("responseId").is_some_and(|v| v.raw()[0] == b'"') && !response.trim().is_empty();
    // A provider may report usage even when a tool attempt invalidated the text.
    let count = |key| {
        body.get(key)
            .map(harness_wire::token)
            .filter(|v| v.parse::<u64>().is_ok())
            .unwrap_or("?")
    };
    let _ = write!(
        usage,
        " · response {} · {} in · {} cached · {} out",
        if identified { response } else { "?" },
        count("inputTokens"),
        count("cachedInputTokens"),
        count("outputTokens")
    );
    if !identified || !body.get("text").is_some_and(|v| v.raw()[0] == b'"') {
        return Err("Codex did not return a final text sample".into());
    }
    let text = body.text("text");
    if text.len() > 64 * 1024 || text.trim().is_empty() || text.contains('\0') {
        return Err("Invalid or oversized Codex text sample".into());
    }
    Ok(text)
}

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "one bounded private request, up to 128 KiB of prompt before JSON escaping"
)]
impl Codex {
    pub(crate) fn with_recording(mut self, enabled: bool) -> Self {
        self.recording = enabled;
        self
    }
    pub(crate) fn with_scoped(mut self, enabled: bool) -> Self {
        self.scoped_text = enabled;
        self
    }

    pub(super) fn remember(&mut self, receipt: Receipt) {
        self.receipts.truncate(RECENT - 1);
        self.receipts.push_front(receipt);
    }

    pub(super) fn sample_tasks(&self, room: &Room, reply: Recent) -> Result<(), String> {
        if !self.scoped_text || room.thread.is_empty() || room.observer.is_some() {
            return Err("No scoped work available here".into());
        }
        let mut out = String::from("Scoped requests · this connection only\n");
        let mut remaining = RECENT;
        for (id, sample) in &self.samples {
            if sample.thread == room.thread {
                remaining -= 1;
                let state = if sample.expires <= Instant::now() {
                    "unknown"
                } else if sample.cancel_sent {
                    "cancelling"
                } else {
                    "pending"
                };
                let _ = writeln!(out, "{} · request {id} · {state}", sample.assignment);
            }
        }
        for receipt in self
            .receipts
            .iter()
            .filter(|r| r.thread == room.thread)
            .take(remaining)
        {
            let _ = writeln!(out, "{} · {}", receipt.assignment, receipt.details);
        }
        reply
            .try_send(Ok(out))
            .map_err(|_| "Task view closed".into())
    }

    pub(super) fn sample_text(
        &mut self,
        room: &Room,
        assignment: &str,
        prompt: &str,
        reply: crate::model::SampleReply,
    ) -> Result<(), String> {
        if !self.scoped_text {
            return Err("Codex lacks isolated text sampling".into());
        }
        if room.thread.is_empty()
            || room.thread.len() > 128
            || room.observer.is_some()
            || assignment.is_empty()
            || assignment.len() > 128
            || !assignment.bytes().all(|b| b.is_ascii_hexdigit())
            || prompt.len() > PROMPT
            || prompt.trim().is_empty()
            || prompt.contains('\0')
        {
            return Err("Invalid scoped assignment or thread".into());
        }
        // The host owns the outcome. Retire unanswered correlations lazily at
        // its 120 s wait limit, even when a cancellation could not be queued.
        let now = Instant::now();
        while let Some(id) = self
            .samples
            .iter()
            .find_map(|(&id, s)| (s.expires <= now).then_some(id))
        {
            let sample = self.samples.remove(&id).expect("expired sample");
            self.remember(sample.finish(id, None));
        }
        if self.samples.len() >= 8
            || self.samples.values().any(|s| s.assignment == assignment)
            || self.receipts.iter().any(|r| r.assignment == assignment)
        {
            return Err("Duplicate assignment or eight scoped calls pending".into());
        }
        self.serial += 1;
        let id = self.serial;
        // The local extension is not in older generated method tables.
        self.send(harness_wire::bounded(format!(
            r#"{{"id":{id},"method":"{METHOD}","params":{{"threadId":{},"prompt":{}}}}}"#,
            quote(&room.thread),
            quote(prompt)
        ))?)?;
        self.samples.insert(
            id,
            Sample {
                thread: room.thread.clone(),
                assignment: assignment.into(),
                reply,
                cancel_sent: false,
                expires: now + std::time::Duration::from_secs(120),
            },
        );
        Ok(())
    }

    pub(super) fn cancel_sample(&mut self, room: &Room, assignment: &str) -> Result<(), String> {
        let (&id, sample) = self
            .samples
            .iter()
            .find(|(_, s)| {
                s.thread == room.thread && s.assignment == assignment && room.observer.is_none()
            })
            .ok_or("No pending scoped assignment here")?;
        if !sample.cancel_sent {
            self.send_cancel(id)?;
            self.samples
                .get_mut(&id)
                .expect("pending sample")
                .cancel_sent = true;
        }
        Ok(())
    }

    fn send_cancel(&mut self, id: u64) -> Result<(), String> {
        self.serial += 1;
        // Cancel acknowledges receipt only. The original call determines the outcome.
        self.send(rpc::request(
            self.serial,
            names::THREAD_SAMPLE_CANCEL,
            &format!(r#"{{"requestId":{id}}}"#),
        )?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::{TryRecvError, sync_channel};

    fn room(thread: &str) -> Room {
        let mut room = Room::default();
        room.thread = thread.into();
        room
    }

    #[test]
    fn only_positive_negotiation_enables_sampling_and_old_servers_still_send() {
        for reply in [
            r#"{"id":0,"result":{}}"#,
            r#"{"id":0,"result":{"scopedText":"true"}}"#,
            r#"{"id":0,"result":{"scopedText":true,"scopedText":false}}"#,
            r#"{"id":0,"result":{"scopedText":true}}"#,
        ] {
            let enabled = handshake(io::sink(), [reply, "\n"].concat().as_bytes()).unwrap();
            assert_eq!(enabled, reply == r#"{"id":0,"result":{"scopedText":true}}"#);
            let (tx, rx) = sync_channel(2);
            let mut provider = new(tx).with_scoped(enabled);
            assert_eq!(
                provider
                    .capabilities()
                    .split_whitespace()
                    .any(|c| c == "scoped"),
                enabled
            );
            let mut rooms = [room("p")];
            if !enabled {
                assert!(
                    provider
                        .scoped(&rooms[0], "ab", "private", sync_channel(1).0)
                        .is_err()
                );
            }
            provider
                .act(&mut rooms, 0, Action::Send("continue"))
                .unwrap();
            let sent = rx.try_recv().unwrap();
            assert_eq!(rpc::parse(&sent).unwrap().name, names::TURN_START);
            assert!(!sent.contains("private"));
            assert!(rx.try_recv().is_err());
        }
    }

    #[test]
    fn reversed_siblings_do_not_touch_the_parent_or_consume_each_others_results() {
        let (tx, rx) = sync_channel(3);
        let mut provider = new(tx).with_scoped(true);
        let mut rooms = [room("parent")];
        let (d, first) = sync_channel(1);
        let (e, second) = sync_channel(1);
        let selected = include_str!("../../../touchstone/execution/tests/child.txt");
        provider.scoped(&rooms[0], "da", selected, d).unwrap();
        assert!(
            provider
                .scoped(&rooms[0], "da", "duplicate", sync_channel(1).0)
                .is_err()
        );
        provider.scoped(&rooms[0], "eb", "compete\r\n", e).unwrap();
        provider.act(&mut rooms, 0, Action::Send("next")).unwrap();
        for text in [selected, "compete\r\n"] {
            let line = rx.try_recv().unwrap();
            let frame = rpc::parse(&line).unwrap();
            assert_eq!(frame.name, METHOD);
            assert_eq!(frame.body.text("threadId"), "parent");
            assert_eq!(frame.body.text("prompt"), text);
            assert_eq!(frame.body.children().count(), 2);
        }
        let ordinary = rx.try_recv().unwrap();
        assert_eq!(
            ordinary,
            r#"{"id":3,"method":"turn/start","params":{"threadId":"parent","input":[{"type":"text","text":"next","text_elements":[]}]}}"#
        );
        for line in [
            r#"{"method":"thread/sample/textDelta","params":{"requestId":1,"delta":"early"}}"#,
            r#"{"id":2,"result":{"responseId":"e","text":"E\n"}}"#,
            r#"{"id":2,"result":{"responseId":"e","text":"late"}}"#,
        ] {
            assert!(matches!(provider.event(&mut rooms, line), Ok(Change::None)));
        }
        assert_eq!(second.try_recv().unwrap().0.unwrap(), "E\n");
        assert_eq!(first.try_recv(), Err(TryRecvError::Empty));
        provider
            .event(
                &mut rooms,
                r#"{"id":1,"result":{"responseId":"d","text":"D"}}"#,
            )
            .unwrap();
        assert_eq!(first.try_recv().unwrap().0.unwrap(), "D");
        assert!(rooms[0].entries.is_empty() && rooms[0].pending && rooms[0].question.is_none());
    }

    #[test]
    fn cancellation_belongs_to_thread_and_waits_for_the_original_rpc() {
        let (tx, rx) = sync_channel(2);
        let mut provider = new(tx).with_scoped(true);
        let mut rooms = [room("p"), room("q")];
        let (reply, result) = sync_channel(1);
        provider.scoped(&rooms[0], "af", "document", reply).unwrap();
        assert!(provider.cancel_scoped(&rooms[1], "af").is_err());
        assert!(
            provider
                .control(
                    &rooms[1],
                    1,
                    names::THREAD_SAMPLE_CANCEL,
                    r#"{"requestId":1}"#,
                    sync_channel(1).0
                )
                .is_err()
        );
        provider.cancel_scoped(&rooms[0], "af").unwrap();
        rx.try_recv().unwrap();
        provider.cancel_scoped(&rooms[0], "af").unwrap();
        assert_eq!(
            rx.try_recv().unwrap(),
            r#"{"id":2,"method":"thread/sample/cancel","params":{"requestId":1}}"#
        );
        assert!(rx.try_recv().is_err(), "repeat cancel wrote another frame");
        provider
            .event(&mut rooms, r#"{"id":2,"result":{}}"#)
            .unwrap();
        assert_eq!(result.try_recv(), Err(TryRecvError::Empty));
        provider
            .event(
                &mut rooms,
                r#"{"id":1,"error":{"code":-32603,"message":"sample canceled"}}"#,
            )
            .unwrap();
        provider
            .event(
                &mut rooms,
                r#"{"id":1,"result":{"responseId":"late","text":"late"}}"#,
            )
            .unwrap();
        assert_eq!(result.try_recv().unwrap().0, Err("cancelled".into()));
        assert!(provider.cancel_scoped(&rooms[0], "af").is_err());
    }

    #[test]
    fn private_inspection_pairs_usage_with_its_request_and_keeps_missing_counts_unknown() {
        let (tx, rx) = sync_channel(2);
        let mut provider = new(tx).with_scoped(true);
        let mut rooms = [room("parent"), room("other")];
        #[expect(
            clippy::disallowed_types,
            reason = "one parent recorder to catch leaks"
        )]
        let recorder: crate::model::Recorder =
            Box::new(|_, _| panic!("private request entered parent history"));
        rooms[0].recorder = Some(recorder);
        let (d, first) = sync_channel(1);
        let (e, second) = sync_channel(1);
        provider.scoped(&rooms[0], "da", "private", d).unwrap();
        provider.scoped(&rooms[0], "eb", "private", e).unwrap();
        assert_eq!(rx.try_iter().count(), 2);
        for frame in [
            r#"{"id":2,"result":{"responseId":"resp_e","text":"E","inputTokens":103,"cachedInputTokens":87,"outputTokens":9}}"#,
            r#"{"id":1,"result":{"responseId":"resp_d","text":null,"inputTokens":null,"cachedInputTokens":0,"outputTokens":-1}}"#,
            r#"{"id":2,"result":{"responseId":"late","text":"duplicate"}}"#,
        ] {
            provider.event(&mut rooms, frame).unwrap();
        }
        assert_eq!(second.try_recv().unwrap().0.unwrap(), "E");
        assert!(first.try_recv().unwrap().0.is_err());
        for slot in [0, 1, 0] {
            let (reply, view) = sync_channel(1);
            provider.tasks(&rooms[slot], slot, reply).unwrap();
            let text = view.try_recv().unwrap().unwrap();
            if slot == 0 {
                assert!(
                    text.contains(
                        "eb · request 2 · completed · response resp_e · 103 in · 87 cached · 9 out"
                    ),
                    "{text}"
                );
                assert!(
                    text.contains(
                        "da · request 1 · failed · response resp_d · ? in · 0 cached · ? out"
                    ),
                    "{text}"
                );
            } else {
                assert!(!text.contains("resp_"));
            }
            assert!(!text.contains("private") && !text.contains("late"));
        }
        assert!(rooms[0].usage.is_empty() && rooms[0].entries.is_empty());
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn task_view_evicts_old_receipts_without_displacing_a_waiter() {
        let (tx, rx) = sync_channel(1);
        let mut provider = new(tx).with_scoped(true);
        let mut rooms = [room("p")];
        let (reply, waiting) = sync_channel(1);
        provider.scoped(&rooms[0], "ff", "pending", reply).unwrap();
        rx.try_recv().unwrap();
        for id in 2..=66 {
            #[expect(
                clippy::disallowed_methods,
                reason = "two decimal digits per test request at most"
            )]
            let key = id.to_string();
            provider
                .scoped(&rooms[0], &key, "work", sync_channel(1).0)
                .unwrap();
            rx.try_recv().unwrap();
            let line = [
                r#"{"id":"#,
                &key,
                r#","result":{"responseId":"ok","text":"done"}}"#,
            ]
            .concat();
            provider.event(&mut rooms, &line).unwrap();
        }
        let (tx, view) = sync_channel(1);
        provider.tasks(&rooms[0], 0, tx).unwrap();
        let text = view.try_recv().unwrap().unwrap();
        assert_eq!(text.lines().skip(1).count(), 64);
        assert!(text.contains("ff · request 1 · pending"));
        assert!(!text.contains("request 2 ·"));
        assert!(text.contains("request 66 · completed"));
        assert_eq!(waiting.try_recv(), Err(TryRecvError::Empty));
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn unanswered_requests_release_capacity_without_replaying_or_misrouting() {
        let (tx, rx) = sync_channel(8);
        let mut provider = new(tx).with_scoped(true);
        let mut rooms = [room("p")];
        let ids = ["1", "2", "3", "4", "5", "6", "7", "8"];
        for id in ids {
            provider
                .scoped(&rooms[0], id, "old", sync_channel(1).0)
                .unwrap();
        }
        assert!(
            provider
                .scoped(&rooms[0], "9", "full", sync_channel(1).0)
                .is_err()
        );
        // The host stopped waiting. A full writer cannot enqueue cancellation.
        for id in ids {
            assert!(provider.cancel_scoped(&rooms[0], id).is_err());
        }
        assert_eq!(rx.try_iter().count(), 8);
        for sample in provider.samples.values_mut() {
            sample.expires = Instant::now();
        }
        assert!(
            provider
                .scoped(&rooms[0], "1", "replay", sync_channel(1).0)
                .is_err()
        );
        let (view, recorded) = sync_channel(1);
        provider.tasks(&rooms[0], 0, view).unwrap();
        assert_eq!(
            recorded
                .try_recv()
                .unwrap()
                .unwrap()
                .matches(" · unknown")
                .count(),
            8
        );
        let (reply, result) = sync_channel(1);
        provider.scoped(&rooms[0], "a", "fresh", reply).unwrap();
        let sent = rx.try_recv().unwrap();
        let frame = rpc::parse(&sent).unwrap();
        assert_eq!(frame.body.text("prompt"), "fresh");
        assert!(rx.try_recv().is_err());
        provider
            .event(
                &mut rooms,
                r#"{"id":1,"result":{"responseId":"r1","text":"old"}}"#,
            )
            .unwrap();
        assert!(matches!(result.try_recv(), Err(TryRecvError::Empty)));
        let line = [
            r#"{"id":"#,
            harness_wire::token(frame.id.unwrap()),
            r#","result":{"responseId":"r2","text":"new"}}"#,
        ]
        .concat();
        provider.event(&mut rooms, &line).unwrap();
        assert_eq!(result.try_recv().unwrap().0.unwrap(), "new");
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn unanswered_cancel_expires_even_when_a_reply_arrives_before_another_dispatch() {
        let (tx, rx) = sync_channel(1);
        let mut provider = new(tx).with_scoped(true);
        let mut rooms = [room("p")];
        let (reply, result) = sync_channel(1);
        provider.scoped(&rooms[0], "a", "old", reply).unwrap();
        rx.try_recv().unwrap();
        provider.cancel_scoped(&rooms[0], "a").unwrap();
        rx.try_recv().unwrap();
        provider.samples.get_mut(&1).unwrap().expires = Instant::now();
        provider
            .event(
                &mut rooms,
                r#"{"id":1,"result":{"responseId":"late","text":"ignore","cachedInputTokens":4}}"#,
            )
            .unwrap();
        assert_eq!(result.try_recv(), Err(TryRecvError::Disconnected));
        let (reply, result) = sync_channel(1);
        provider.tasks(&rooms[0], 0, reply).unwrap();
        assert!(
            result
                .try_recv()
                .unwrap()
                .unwrap()
                .contains("unknown · response late · ? in · 4 cached")
        );
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn missing_or_malformed_final_output_fails_and_disconnect_is_unknown() {
        for line in [
            r#"{"id":1,"result":{"responseId":"r","text":null}}"#,
            r#"{"id":1,"result":{"responseId":"r","text":7}}"#,
            r#"{"id":1,"result":{"text":"unidentified"}}"#,
            r#"{"id":1,"result":{"responseId":"r\nforged","text":"injected"}}"#,
            r#"{"id":1,"result":{"responseId":"r","text":"ok","text":"late"}}"#,
            r#"{"id":1,"result":{"responseId":"r","text":"  "}}"#,
            r#"{"id":1,"error":{"code":-32603,"message":"refused"}}"#,
            "",
        ] {
            let (tx, rx) = sync_channel(1);
            let mut provider = new(tx).with_scoped(true);
            let mut rooms = [room("parent")];
            let (reply, result) = sync_channel(1);
            provider.scoped(&rooms[0], "d", "worker", reply).unwrap();
            rx.try_recv().unwrap();
            if line.is_empty() {
                provider.shutdown();
                assert_eq!(result.try_recv(), Err(TryRecvError::Disconnected));
                assert_eq!(rx.try_recv().unwrap(), "");
            } else {
                provider.event(&mut rooms, line).unwrap();
                assert!(result.try_recv().unwrap().0.is_err());
            }
            assert!(rx.try_recv().is_err());
        }
    }
}
