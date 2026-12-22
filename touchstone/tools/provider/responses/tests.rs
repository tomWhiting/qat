use super::*;
use responses_sdk::rt;

const CALL: &str =
    r#"{"type":"function_call","id":"fc_1","name":"follow","arguments":"{}","call_id":"c"}"#;
const TEXT: &str = r#"{"type":"message","id":"m1","role":"assistant","status":"completed","content":[{"type":"output_text","text":"Answer.\n","annotations":[]}]}"#;

fn request(tools: bool) -> Request<'static> {
    Request {
        persistent: false,
        model: Some("test"),
        system: "Pinned prompt",
        prompt: "Task",
        context: "Older selection\n",
        tools,
    }
}

fn parse(text: &str) -> Json {
    Json::parse(text.as_bytes()).expect("valid fixture")
}

#[test]
fn stateless_continuation_fits_the_pinned_request_schema() -> Result<()> {
    let request = request(true);
    let mut session = Session::new(&request, "test", 4096, (false, false))?;
    session.push(message(request.context, request.prompt))?;
    session.push(parse(
        r#"{"type":"reasoning","id":"r","summary":[],"encrypted_content":"ciphertext"}"#,
    ))?;
    session.push(parse(CALL))?;
    session.push(parse(
        r#"{"type":"function_call_output","call_id":"c","output":"data"}"#,
    ))?;
    session.push(replay(&parse(TEXT))?)?;
    let full = parse(&TEXT.replace("\"annotations\":[]", "\"annotations\":[],\"logprobs\":[]"));
    session.push(replay(&full)?)?;
    session.push(message("", "Next"))?;
    let body = session
        .template
        .with_input(session.input)
        .build()
        .request_body()
        .expect("valid continuation");
    assert_eq!(
        body.get("tools")
            .and_then(Json::as_array)
            .expect("namespace")[0]
            .get("tools")
            .and_then(Json::as_array)
            .expect("tools")
            .len(),
        4
    );
    let input = body.get("input").and_then(Json::as_array).expect("input");
    assert_eq!(
        input[1].get("encrypted_content").and_then(Json::as_str),
        Some("ciphertext")
    );
    assert_eq!(
        input[4].get("content").and_then(Json::as_str),
        Some("Answer.\n")
    );
    assert_eq!(input[5], full);
    assert!(body.get("previous_response_id").is_none());
    Ok(())
}

#[test]
fn repeated_ambiguous_or_forbidden_calls_never_dispatch() {
    let foreign = parse(&CALL.replacen('{', r#"{"namespace":"foreign","#, 1));
    assert!(inspect(&[foreign], true, &mut HashSet::new()).is_err());
    let mut seen = HashSet::new();
    assert!(inspect(&[parse(CALL)], false, &mut seen).is_err());
    let ambiguous = CALL.replace(r#""call_id":"c""#, r#""call_id":"c","call_id":"d""#);
    assert!(inspect(&[parse(&ambiguous)], true, &mut seen).is_err());
    assert!(inspect(&[parse(CALL), parse(CALL)], true, &mut seen).is_err());
    assert!(inspect(&[parse(CALL)], true, &mut seen).is_err());
}

#[test]
fn encrypted_replay_uses_the_completed_reasoning_item() -> Result<()> {
    let completed =
        r#"{"type":"reasoning","id":"rs_1","summary":[],"encrypted_content":"complete"}"#;
    let stream = format!(
        "data: {{\"type\":\"response.output_item.added\",\"item\":{}}}\n\n\
         data: {{\"type\":\"response.output_item.done\",\"item\":{completed}}}\n\n\
         data: {{\"type\":\"response.completed\",\"response\":{{\"id\":\"r\",\"status\":\"completed\",\"output\":[{{\"type\":\"reasoning\",\"id\":\"rs_1\",\"summary\":[]}}, {TEXT}]}}}}\n\n",
        completed.replace("complete", "partial"),
    );
    let mut client = Client::new(Stream(stream), "https://test.invalid", vec![], 4096);
    let request = request(false);
    let mut session = Session::new(&request, "test", 4096, (false, false))?;
    session.push(message(request.context, request.prompt))?;
    assert_eq!(session.turn(&mut client, &request)?.0, "Answer.\n");
    assert_eq!(session.input[1].as_json(), &parse(completed));
    Ok(())
}

struct Stream(String);
impl Transport for Stream {
    fn send(
        &mut self,
        request: rt::Request,
    ) -> std::result::Result<rt::Response, rt::TransportError> {
        assert!(!self.0.is_empty(), "unexpected retry");
        let body = Json::parse(&request.body.expect("body")).expect("request");
        assert!(body.get("tools").is_none());
        Ok(rt::Response {
            status: 200,
            headers: vec![("Content-Type".into(), "text/event-stream".into())],
            body: rt::bytes_body(std::mem::take(&mut self.0).into_bytes()),
        })
    }
}

#[test]
fn only_a_completed_answer_counts() -> Result<()> {
    let request = request(false);
    let start = "data: {\"type\":\"response.created\",\"response\":{\"id\":\"r\"}}\n\ndata: {\"type\":\"response.output_text.delta\",\"delta\":\"provisional\"}\n\n";
    let end = format!(
        "data: {{\"type\":\"response.completed\",\"response\":{{\"id\":\"r\",\"status\":\"completed\",\"output\":[{TEXT}]}}}}\n\n"
    );
    let run = |end: &str, budget| {
        let mut client = Client::new(
            Stream(format!("{start}{end}")),
            "https://test.invalid",
            vec![],
            4096,
        );
        let mut session = Session::new(&request, "test", budget, (false, false))?;
        session.push(message(request.context, request.prompt))?;
        session.turn(&mut client, &request).map(|v| v.0)
    };
    assert_eq!(run(&end, 4096)?, "Answer.\n");
    assert!(run(&end, 1).is_err());
    assert!(run("", 4096).is_err());
    assert!(
        run(
            &end.replace("response.completed", "response.incomplete"),
            4096
        )
        .is_err()
    );
    assert!(run(&end.replace("\"r\"", "\"other\""), 4096).is_err());
    assert!(run(&end.replace(TEXT, CALL), 4096).is_err());
    assert!(run(&end.replace("output_text", "refusal"), 4096).is_err());
    Ok(())
}

#[test]
fn storage_and_live_continuation_are_independent() -> Result<()> {
    let request = request(true);
    for store in [true, false] {
        for chain in [true, false] {
            let config = format!(
                r#"{{"responses_store":{store},"responses_previous_response_id":{chain}}}"#
            );
            let options = crate::profile::parse_response_options(&config)?;
            let mut session = Session::new(&request, "test", 4096, options)?;
            session.add_prompt("", "First")?;
            assert_eq!(session.advance(&parse(r#"{"id":"resp_first"}"#))?, chain);
            session.add_prompt("", "Second")?;
            assert_eq!(session.advance(&parse(r#"{"id":"resp_second"}"#))?, chain);
            session.add_prompt("", "Third")?;
            let body = session
                .template
                .with_input(session.input)
                .build()
                .request_body()
                .expect("continuation");
            assert_eq!(body.get("store"), Some(&Json::Bool(store)));
            assert_eq!(
                body.get("previous_response_id").and_then(Json::as_str),
                chain.then_some("resp_second")
            );
            assert_eq!(
                body.get("input")
                    .and_then(Json::as_array)
                    .expect("input items")
                    .len(),
                if chain { 1 } else { 3 }
            );
        }
    }
    assert!(crate::profile::parse_response_options(r#"{"responses_store":"false"}"#).is_err());
    assert!(
        crate::profile::parse_response_options(
            r#"{"responses_store":true,"responses_store":false}"#
        )
        .is_err()
    );
    Ok(())
}
