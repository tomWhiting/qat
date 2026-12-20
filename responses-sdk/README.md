# Responses SDK for Rust

This standalone crate builds requests and reads replies over a caller-supplied
transport. Both generation and the SDK use Rust. The only Cargo dependency is
the local [Ferry runtime](../ferry/runtime), which uses the standard library.
Generation and normal builds require neither registry packages nor Node.
The pinned schema audit passes. This is an offline-tested SDK with an
external transport interface. The limits of the evidence are below.

## Use

Pass an implementation of `rt::Transport` and an explicit byte budget. Put
authorization and any project headers in the client headers. Treat request
objects, response bodies and error payloads as sensitive.

```rust
use responses_sdk::{Client, Error, Payload, Transport, types::CreateResponse};

fn ask(http: impl Transport, key: &str, model: &str, input: &str, limit: usize)
    -> Result<String, Error>
{
    let headers = vec![("Authorization".into(), format!("Bearer {key}"))];
    let mut client = Client::new(http, "https://api.openai.com/v1", headers, limit);
    let reply = client.create(CreateResponse::builder()
        .with_model(model).with_input(input).with_store(false))?;
    match reply.body {
        Payload::Json(response) => Ok(response.collect_output_text()),
        Payload::Stream(_) => Err(Error::Invalid("unexpected event stream")),
    }
}
```

[Wire tests](tests/wire.rs) exercise every generated HTTP method. A real
transport owns TLS, deadlines, redirect policy, header validation and frame
limits. The SDK makes one send per call. It never reconnects or retries.
Use `reply.meta.request_id()` and `response.usage()` for inspection. Accessors
return `Option<&Json>` so absent, null, and future fields stay distinct.
Pass `Null` to a nullable setter for explicit null. Omit the setter for
absence. The byte budget
applies to a buffered HTTP body, a pending SSE event, or a received socket
message. The socket check runs after the transport has allocated its frame.

The generator follows references and union branches to constrain each setter.
For instance, text and message lists are both valid input.

```rust
use responses_sdk::{Null, types::{CreateResponse, EasyInputMessage}};

let body = CreateResponse::builder()
    .with_input(vec![
        EasyInputMessage::builder().with_role("developer").with_content("Answer briefly."),
        EasyInputMessage::builder().with_role("user").with_content("Hello"),
    ])
    .with_previous_response_id(Null)
    .build();
body.validate().unwrap();
```

A boolean cannot be passed as input.

```compile_fail,E0277
use responses_sdk::types::CreateResponse;
let body = CreateResponse::builder().with_input(true);
```

The client checks outgoing bodies, parameters and socket messages before
sending. This includes data supplied through `with_raw`. An `Error::Schema`
carries a JSON Pointer relative to the checked value and the failed rule.
For a heterogeneous list, wrap the items with the relevant union's
`view` constructor, such as `InputItem::view(item.into_json())`.
Views preserve data and do not run validation on construction. Use
`record.validate()` for explicit checks on received data.

Use `with_stream(true)` for SSE and iterate `Payload::Stream`. Check the
terminal tag explicitly. Failure and incomplete events retain their payloads.
EOF or a done marker without a dispatched terminal event reports interruption.
For WebSocket, supply `rt::Connect`, call `connect()`, then `socket.send` and
`socket.receive`. A closed peer returns `None`. Keep track of pending lanes by
`stream_id`. The standard sender rejects HTTP-only stream and background
flags on response creation. Both error layouts retain the original JSON.
Use `send_beta` with a `BetaClientKind` on a connection configured for beta
events. The caller supplies any negotiation headers.

## Reproduce

Run from this directory. The first command downloads the pinned source files
only. Skip it when the inputs are present. Generation checks their SHA-256
digests using `shasum`. The generated Rust is included, so ordinary builds and
wire tests require no download.

```sh
sh fetch.sh
cargo run --offline --locked --bin generate -- --check
cargo run --offline --locked --bin generate -- --contract
cargo test --offline --locked
cargo clippy --offline --locked --all-targets --no-deps -- -D warnings
cargo run --offline --locked --bin audit -- --details
# Optional independent regex comparison using Node
cargo test --offline --locked --lib -- --ignored --nocapture
```

Run `generate` without flags to replace `src/generated.rs` and `src/rules.json`. The contract
command writes `.inputs/contract.json` with the original path objects,
transitive references and WebSocket roots. It preserves inline schemas,
constraints and examples for inspection. It is a slice of the source,
without unrelated paths or global OpenAPI configuration.

## Evidence and gaps

The [OpenAPI snapshot](https://github.com/openai/openai-openapi/blob/a87fd4c77133a1d3142804403c8c277d9bfe85e4/openapi.json)
drives generation. The [TypeScript snapshot](https://github.com/openai/openai-node/tree/37f3d4cea93d6fa172fabef3eda09f047eb298c1/src/resources/responses)
serves as a separate reference. Neither source is executed.

- Regeneration matched byte for byte. The contract slice matched the original
  JSON for 14 operations, 1,006 named schemas and three reusable responses.
  This includes seven beta HTTP variants as written in the spec. Query arrays
  use repeated keys. Neither beta routing nor query serialization has been
  compared with a live server.
- The audit compares 3,337 flattened named properties plus six inline deletion
  fields against the generated Rust argument types. All 1,039 generated
  rule sets are checked against their source assertions, including 31
  parameter schemas. Four fields accept any JSON value by definition.
  Two arrays require an audio member while leaving the other elements open.
  Run `audit --details` for their names.
- The TypeScript check reads declarations in the pinned files. It compares
  eight interfaces and all 130 event payloads across three standard unions.
  The stream has 59 distinct tags, the socket client five and the socket
  server 65. Two server error layouts share a tag. The token-count body
  retains `access_programs` from OpenAPI, absent in the pinned TypeScript.
- Validation targets these pinned schemas. It treats format, defaults and
  descriptive metadata as annotations. It checks the actual union branches
  independently of discriminator hints. The 20 pattern implementations
  were checked against JavaScript on 415 inputs each. JSON nesting is bounded
  by Ferry's parser limit. The implementation is specific to this vocabulary.
- The TypeScript check does not run the upstream SDK or compare its entire
  semantic type graph. A passing audit covers the pinned schema. It cannot
  guarantee live compatibility or detect all future server behaviour.
  No credentials, live model calls or network transport were used in tests.
