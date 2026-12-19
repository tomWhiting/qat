//! A typed caller of the generated Resend crate. Expected requests are the
//! bytes the TypeScript SDK sent for the fixtures named in each test.

use ferry_resend::client::{Client, Config};
use ferry_resend::ops::emails;
use ferry_resend::rt::{
    Error, Json, Nullable, Request, Response, Transport, TransportError, bytes_body,
};
use ferry_resend::types::emails::interfaces::create_email_options_interface as send;

/// Answers one request, after checking it is the one the SDK sent.
struct Replay {
    expect: Request,
    status: u16,
    body: &'static str,
    sent: usize,
}

impl Transport for Replay {
    fn send(&mut self, request: Request) -> Result<Response, TransportError> {
        assert_eq!(request, self.expect);
        self.sent += 1;
        Ok(Response {
            status: self.status,
            headers: vec![("content-type".to_owned(), "application/json".to_owned())],
            body: bytes_body(self.body.as_bytes().to_vec()),
        })
    }
}

fn client(expect: Request, status: u16, body: &'static str) -> Client<Replay> {
    Client {
        config: Config::new("ferry-api-key".to_owned()),
        transport: Replay {
            expect,
            status,
            body,
            sent: 0,
        },
    }
}

fn headers(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect()
}

/// Fixture "typed caller, send without attachments".
#[test]
fn send_email_sends_the_sdk_bytes() {
    let mut payload = send::CreateEmailOptions::new(send::CreateEmailOptionsTo::Items(vec![
        "delivered@resend.dev".to_owned(),
    ]));
    payload.from = Some("Acme <onboarding@resend.dev>".to_owned());
    payload.subject = Some("hello world".to_owned());
    payload.html = Some("<p>it works!</p>".to_owned());
    payload.reply_to = Some(send::CreateEmailOptionsReplyTo::Text(
        "support@acme.test".to_owned(),
    ));
    payload.scheduled_at = Some("2026-12-20T09:00:00Z".to_owned());
    let mut tag = send::Tag::new();
    tag.name = Some("category".to_owned());
    tag.value = Some("confirm_email".to_owned());
    payload.tags = Some(vec![tag]);
    let mut options = send::CreateEmailRequestOptions::new();
    options.idempotency_key = Some("welcome-user/123".to_owned());

    let expect = Request {
        method: "POST".to_owned(),
        url: "https://api.resend.com/emails".to_owned(),
        headers: headers(&[
            ("authorization", "Bearer ferry-api-key"),
            ("content-type", "application/json"),
            ("idempotency-key", "welcome-user/123"),
        ]),
        body: Some(
            br#"{"from":"Acme <onboarding@resend.dev>","html":"<p>it works!</p>","reply_to":"support@acme.test","scheduled_at":"2026-12-20T09:00:00Z","subject":"hello world","tags":[{"name":"category","value":"confirm_email"}],"to":["delivered@resend.dev"]}"#
                .to_vec(),
        ),
    };
    let mut client = client(
        expect,
        200,
        r#"{"id":"49a3999c-0ce1-4ea6-ab68-afcd6dc2e794"}"#,
    );
    let args = emails::send::Args {
        payload,
        request_options: Some(options),
    };
    let reply = emails::send::call(&mut client, &args).expect("the email is accepted");
    assert_eq!(client.transport.sent, 1);
    assert_eq!(
        reply.value.id.as_deref(),
        Some("49a3999c-0ce1-4ea6-ab68-afcd6dc2e794")
    );
    assert!(reply.notes.is_empty());
}

/// Fixture "get email, null members stay null and absent members stay absent".
#[test]
fn get_email_keeps_null_apart_from_absent() {
    let expect = Request {
        method: "GET".to_owned(),
        url: "https://api.resend.com/emails/4ef9a417-02e9-4d39-ad75-9611e0fcc33c".to_owned(),
        headers: headers(&[
            ("authorization", "Bearer ferry-api-key"),
            ("content-type", "application/json"),
        ]),
        body: None,
    };
    let body = r#"{"object":"email","id":"4ef9a417-02e9-4d39-ad75-9611e0fcc33c","to":["delivered@resend.dev"],"from":"Acme <onboarding@resend.dev>","created_at":"2023-04-03T22:13:42.674981+00:00","subject":"Hello World","html":"Congrats on sending your <strong>first email</strong>!","text":null,"bcc":null,"cc":null,"reply_to":null,"last_event":"delivered","scheduled_at":null,"tags":[{"name":"category","value":"confirm_email"}]}"#;
    let mut client = client(expect, 200, body);
    let args = emails::get::Args {
        id: "4ef9a417-02e9-4d39-ad75-9611e0fcc33c".to_owned(),
        request_options: None,
    };
    let email = emails::get::call(&mut client, &args)
        .expect("the email is found")
        .value;
    // Sent as null: present, and null.
    assert_eq!(email.text, Some(Nullable::Null));
    assert_eq!(email.scheduled_at, Some(Nullable::Null));
    // Not sent at all: absent.
    assert_eq!(email.message_id, None);
    assert_eq!(email.topic_id, None);
    assert_eq!(email.subject.as_deref(), Some("Hello World"));
    assert!(email.extra.is_empty());
    // Encoding the value again keeps the distinction.
    let again = ferry_resend::rt::Encode::encode(&email);
    assert_eq!(again.get("text"), Some(&Json::Null));
    assert_eq!(again.get("message_id"), None);
}

/// Fixture "send email, validation error".
#[test]
fn a_refused_email_is_an_api_error_with_the_body() {
    let mut payload = send::CreateEmailOptions::new(send::CreateEmailOptionsTo::Text(
        "delivered@resend.dev".to_owned(),
    ));
    payload.from = Some("Acme <onboarding@resend.dev>".to_owned());
    payload.subject = Some("hello".to_owned());
    payload.text = Some("hi".to_owned());
    let expect = Request {
        method: "POST".to_owned(),
        url: "https://api.resend.com/emails".to_owned(),
        headers: headers(&[
            ("authorization", "Bearer ferry-api-key"),
            ("content-type", "application/json"),
        ]),
        body: Some(
            br#"{"from":"Acme <onboarding@resend.dev>","subject":"hello","text":"hi","to":"delivered@resend.dev"}"#
                .to_vec(),
        ),
    };
    let body = r#"{"statusCode":422,"name":"validation_error","message":"The `from` field must be a verified domain."}"#;
    let mut client = client(expect, 422, body);
    let args = emails::send::Args {
        payload,
        request_options: None,
    };
    match emails::send::call(&mut client, &args) {
        Err(Error::Api(error)) => {
            assert_eq!(error.status, 422);
            assert_eq!(error.body, body.as_bytes());
            let name = error.json.as_ref().and_then(|json| json.get("name"));
            assert_eq!(name.and_then(Json::as_str), Some("validation_error"));
        }
        other => panic!("expected an API error, got {other:?}"),
    }
}

/// An input the generator could not carry across is refused, not dropped.
#[test]
fn an_ungenerated_input_is_refused_before_anything_is_sent() {
    let mut payload = send::CreateEmailOptions::new(send::CreateEmailOptionsTo::Text(
        "delivered@resend.dev".to_owned(),
    ));
    payload.react = Some(Json::String("<Welcome />".to_owned()));
    let args = emails::send::Args {
        payload,
        request_options: None,
    };
    let config = Config::new("ferry-api-key".to_owned());
    let refused = emails::send::request(&config, &args).expect_err("react is not generated");
    assert!(refused.to_string().contains("payload.react"), "{refused}");
}
