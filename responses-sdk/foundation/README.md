# macOS transport

Use [touchstone-responses](TOUCHSTONE.md) to run a tool-free Touchstone
assignment. For a standalone Rust application, the [example](examples/ask.rs)
shows a single HTTP call. The adapter uses Apple URLSession for HTTP, SSE
and WebSocket traffic. All Cargo dependencies are local. The portable
[SDK](../README.md) can also use other transports.

Build on macOS with Xcode Command Line Tools. From this directory run

```sh
cargo build --release --offline --locked --bin touchstone-responses --example ask
cargo test --offline --locked
cargo clippy --offline --locked --all-targets --no-deps -- -D warnings
```

The example reads a key from `OPENAI_API_KEY`, a model from its first argument
and a prompt from stdin. Running it with those inputs makes a billable request.
Building and testing it needs no key.

## Repeated calls and simultaneous work

```rust
use responses_foundation::Foundation;
use responses_sdk::{Client, Headers};
use std::time::Duration;

fn client(headers: Headers) -> Client<responses_foundation::Pooled> {
    let limit = 16 * 1024 * 1024;
    let transport = Foundation {
        timeout: Duration::from_secs(120),
        max_message_bytes: limit,
    }.pooled();
    Client::new(transport, "https://api.openai.com/v1", headers, limit)
}
```

Use one pooled client per credential scope. Dropping an HTTP body frees
its slot and cancels any unread work. The pool retains one idle URLSession
so Apple can reuse connections. Overlapping responses get independent
sessions. A slow event stream can therefore wait for another HTTP call
without holding that call's delegate queue. An unpooled `Foundation` opens
a fresh session for each call. A single-use launcher has no cross-process pool.

`client.connect()` gives a sequential socket. For simultaneous reads
and writes use `client.connect_shared()`. Clone the handle for a writer
or cancellation owner. All clones share one WebSocket, with one active
read and one active write. Keep one reader and dispatch by stream ID.
The SDK does no background buffering, lane scheduling or replay.
`socket.close()` wakes pending operations on all clones. Dropping the last
handle cancels the task. Inspect `socket.connection().peer_close()` on
the shared socket for a reported close code and raw reason. A normal close
ends the stream. A failure or timeout terminates the connection. A send
acknowledgement alone cannot establish delivery.

Use this blocking adapter off the UI thread. Set a timeout and an incoming
message limit. Each native wait is bounded and URLSession gets request and
resource timeouts. The SDK separately bounds buffered HTTP bodies and
individual SSE events. URLSession controls internal buffering, connection
reuse, TLS and some header handling, including coalescing response fields.
There is no wire capture. Use HTTPS and WSS. The fixture can use cleartext
on 127.0.0.1. Redirect following, cookies, shared credential storage and
caching are disabled.

## Verification

The [in-process test](tests/bridge.m) runs the production Objective-C
bridge with a private URLProtocol and a stand-in socket task. It abandons a
body, times out a stalled producer, delivers old callbacks during a fresh
request, sends during a blocked
receive, cancels another read and rejects sends after timeout or peer close.
It opens no listening socket. The [SDK tests](../tests/wire.rs) exercise
typed events, interleaved lanes, budgets and interruptions.

The optional `cargo test --offline --locked --test network -- --ignored`
requires permission to bind 127.0.0.1. Its Python standard-library peer
uses dummy credentials and a watchdog. It checks HTTP connection reuse by
client port, HTTP errors, redirect refusal, incremental SSE and one real
WebSocket carrying two lanes. Only this fixture uses Python. The separate
[launcher checks](tests/touchstone.rs) use Rust. Cargo's offline flag applies
to dependency fetching.

### Verification record, 20 December 2026

On macOS 26.6.2 arm64, checkout `875044d` with working changes, the
release build, formatting checks, Clippy and offline tests passed in this
crate and the SDK. Regeneration was byte-identical and the executable
TypeScript comparison passed. `cargo tree --offline --locked` showed only
the local SDK and Ferry runtime. `otool -L target/release/touchstone-responses`
listed Apple system libraries only.

A real [Touchstone preflight refusal](tests/touchstone.rs) with a selected
row and private profile reached Follow. Recording transports covered
successful requests, exact inputs, usage and answer selection. The native
in-process tests covered callback races. The listening socket required
by the loopback tests was blocked. Actual connection reuse, a WebSocket
upgrade and a successful native assignment through Follow remain to be
verified with the two optional suites. No live provider requests or
network latency measurements were made.
