//! Run explicitly with a model argument, OPENAI_API_KEY, and a prompt on stdin.
use responses_foundation::Foundation;
use responses_sdk::{Client, Error, Payload, types::CreateResponse};
use std::{env, io, process::ExitCode, time::Duration};

fn main() -> ExitCode {
    let (Some(model), Ok(key)) = (env::args().nth(1), env::var("OPENAI_API_KEY")) else {
        eprintln!("Provide a model argument and set OPENAI_API_KEY.");
        return ExitCode::FAILURE;
    };
    let Ok(input) = io::read_to_string(io::stdin()) else {
        return ExitCode::FAILURE;
    };
    if key.is_empty() || input.trim().is_empty() {
        eprintln!("Provide a key and a prompt on stdin.");
        return ExitCode::FAILURE;
    }
    // Example budgets only. Applications should choose their own.
    let bytes = 16 * 1024 * 1024;
    let adapter = Foundation {
        timeout: Duration::from_secs(120),
        max_message_bytes: bytes,
    };
    let mut client = Client::new(adapter, "https://api.openai.com/v1", auth(key), bytes);
    match client.create(
        CreateResponse::builder()
            .with_model(model)
            .with_input(input)
            .with_store(false),
    ) {
        Ok(reply) => {
            let Payload::Json(response) = reply.body else {
                return ExitCode::FAILURE;
            };
            if response.status().and_then(|v| v.as_str()) != Some("completed") {
                eprintln!(
                    "Response did not complete. Request ID {:?}",
                    reply.meta.request_id()
                );
                return ExitCode::FAILURE;
            }
            println!("{}", response.collect_output_text());
            return ExitCode::SUCCESS;
        }
        Err(Error::Http { meta, .. }) => {
            eprintln!("HTTP {}. Request ID {:?}", meta.status, meta.request_id())
        }
        Err(Error::Schema(v)) => eprintln!("Invalid request at {} ({})", v.pointer, v.rule),
        Err(Error::Transport(e)) => eprintln!("{e}"),
        Err(_) => eprintln!("Unexpected response."),
    }
    ExitCode::FAILURE
}
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "The client takes ownership of the authorization header"
)]
fn auth(key: String) -> responses_sdk::Headers {
    vec![("Authorization".into(), format!("Bearer {key}"))]
}
