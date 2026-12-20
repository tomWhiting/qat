//! Callers of the generated crates live in `tests/`. Each builds typed
//! arguments, sends them through a transport that checks the request against
//! what the TypeScript SDK sent for the same scenario (recorded by
//! `ferry verify` from `apis/<api>/fixtures.json`), and reads a typed result.
