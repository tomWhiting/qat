# Touchstone worker over the Responses API

For interactive sessions, streaming and tools use Touchstone’s
[built-in Responses provider](../../touchstone/tools/README.md#direct-responses-on-macos).

`touchstone-responses` is an opt-in [Touchstone launcher](../../touchstone/tools/README.md#agent-launchers-and-profiles).
It answers one assignment with one Responses API request and prints the
answer. It offers the model no tools, keeps nothing between calls and never
sends a second request. It builds on macOS only, as the
[Foundation transport](README.md) does.

## Use

Build from this directory. Use a [selected Touchstone session](../../touchstone/tools/README.md#try-it),
set `TS` to the absolute path of its executable and provide an API key in
the environment. Run the assignment from the intended project directory.
Only override the endpoint if you trust it with the key and selected data.

```sh
cargo build --release --offline --locked --bin touchstone-responses
worker="$PWD/target/release/touchstone-responses"
export TOUCHSTONE_MODEL=REPLACE_WITH_A_MODEL_ID
cd /path/to/project
TOUCHSTONE_AGENT="$worker" "$TS" agent '{"description":"Review the decision","prompt":"What evidence is missing?","profile":"reviewer","anchor":"REPLACE_WITH_BINDING_ID"}'
```

Use a binding or other reference as an anchor to include evidence. Without an anchor or piped input, the launcher receives no historical rows. A real request may be billed. Follow the
returned reference for the answer. The run's stderr holds the receipt.

| Variable | Required | Meaning |
|---|---|---|
| `OPENAI_API_KEY` | Yes | Sent as the bearer token. Visible ASCII without spaces. Never printed. |
| `TOUCHSTONE_MODEL` | Yes | The model ID. There is no default. |
| `TOUCHSTONE_SYSTEM_PROMPT` | Set by Touchstone | Sent unchanged as `instructions`. |
| `TOUCHSTONE_RESPONSES_URL` | No | Base URL. Default `https://api.openai.com/v1`. Accepts `https://` anywhere or `http://127.0.0.1` for a local peer, without a query, fragment or credentials. |
| `TOUCHSTONE_RESPONSES_TIMEOUT_SECONDS` | No | Deadline for the whole exchange. Default 300, from 1 to 3600. |
| `TOUCHSTONE_RESPONSES_INPUT_BYTES` | No | Most bytes of assignment, selected rows and instructions together. Default 4 MiB, at most 64 MiB. |
| `TOUCHSTONE_RESPONSES_REPLY_BYTES` | No | Most bytes of reply body. Default 16 MiB, at most 64 MiB. |

## What is sent

One `POST {base}/responses` with `store` false and no `tools`, `stream` or
conversation.

- `instructions` is `TOUCHSTONE_SYSTEM_PROMPT` as received, including the
  literal `$TOUCHSTONE_HISTORY`.
- `input` is one user message. When rows were selected, its first text part
  is standard input as received. Its last text part is the argument as
  received: the profile body, a divider and the task when a profile applies.
- Each of the three appears once. Nothing is trimmed, labelled or rewritten.

The system prompt names Shell, Agent, Bind and Follow. This worker cannot
run them, whatever the profile says. A profile with `tools: []` matches what
it does. With any other profile the model may describe a call it cannot make.

## What comes back

| Stream | On success | Otherwise |
|---|---|---|
| stdout | The answer's text, byte for byte, with nothing added | Empty |
| stderr | One line starting `touchstone-responses: receipt` | One line saying why |
| Exit | 0 | 2 when nothing was sent, 1 when dispatch was attempted but no usable answer was returned |

The answer is the text of the output messages whose `phase` is
`final_answer`. When no message has that phase, it is the text of the
messages with no phase. Commentary is never included.

A receipt lists what the reply reported, in this order, leaving out whatever
is absent: `response`, `request` (the `x-request-id` header), `model`,
`status`, `input_tokens`, `cached_tokens`, `output_tokens`,
`reasoning_tokens` and `total_tokens`. A failure after a reply carries the
same fields. Values are copied whole. Any character other than an ASCII
letter, a digit or one of `-_.:/+` is percent-encoded as UTF-8 bytes. Decode once to recover the original value.

```text
touchstone-responses: receipt response=resp_1 request=req_7 model=model-x-2026 status=completed input_tokens=40 cached_tokens=32 output_tokens=9 reasoning_tokens=3 total_tokens=49
```

## Refusals and failures

Nothing is sent (exit 2) when a setting is missing or out of range, the
argument count is not one, the assignment is empty, an input is not UTF-8,
the inputs exceed their budget or the request fails the SDK's schema check.
Standard input is read one byte past the budget and no further.

The request counts as failed (exit 1), with no answer printed, when

- the transport cannot connect, the deadline passes or the reply exceeds
  its budget
- the status is not 2xx, reported with the error's `type` and `code` only
- the body is not a JSON object, or the response is not `completed`
- `status`, `output` or a field used to select answer text is ambiguous,
  an output item has no type or a message is incomplete or malformed
- the answer holds a refusal or any part other than text, even beside text
- the answer is empty

Error bodies and transport messages are never printed. An error message
from the service can repeat part of the key.

## Checks

From this directory the following commands use a recording transport,
exercise the built launcher and drive a real Touchstone refusal in an
isolated checkout. They need no sockets, credentials or live histories.

```sh
cargo test --offline --locked --bin touchstone-responses
cargo test --offline --locked --test touchstone
cargo build --offline --locked --manifest-path ../../touchstone/Cargo.toml -p touchstone-tools
export TOUCHSTONE_TS="$PWD/../../touchstone/target/debug/ts"
cargo test --offline --locked --test touchstone preflight_refusal -- --ignored
```

The optional integration checks below bind 127.0.0.1 and use a dummy key.
They cover a complete response, HTTP failure, timeout and a successful
`ts agent` assignment read back with Follow. The Touchstone tests use Git
under Cargo’s test directory and clean up their own fixtures.

```sh
cargo test --offline --locked --test touchstone -- --ignored
```

## Limits

- No live request has been made. Agreement with the service rests on the
  SDK's pinned schema and these local peers.
- The request is not streamed, so nothing is shown until the whole reply
  arrives, and a long answer must finish within the deadline.
- A reply cut off by the deadline or a lost connection leaves no partial
  answer. The service may still have done and billed the work. Start a new
  attempt explicitly.
- The worker bounds input bytes before JSON escaping and reply bytes before
  parsing. Escaped data, decoded objects and OS buffers add memory overhead.
- The key reaches the worker through the environment of the process that
  runs Touchstone. Other processes of the same user may be able to read it.
