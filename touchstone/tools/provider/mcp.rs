//! Local stdio only. A tool name never selects an executable or a checkout.
use crate::{Fields, Result, bad, json, quote};
use std::io::{self, Write};

fn response(line: &str) -> Result<Option<String>> {
    let msg = json::object(line)?;
    msg.check(&["jsonrpc", "method", "id", "params"])?;
    if msg.need("jsonrpc")? != "2.0" {
        return Err(bad("expected JSON-RPC 2.0"));
    }
    let method = msg.need("method")?;
    let Some(id) = msg.get("id") else {
        return Ok(None);
    };
    let id = json::raw(id);
    if !id.starts_with('"') && id.parse::<i64>().is_err() {
        return Err(bad("invalid request id"));
    }
    let params = msg.get("params");
    let result = match method.as_str() {
        "initialize" => {
            let version = params
                .and_then(|p| p.text("protocolVersion").ok().flatten())
                .filter(|v| {
                    matches!(
                        v.as_str(),
                        "2024-11-05" | "2025-03-26" | "2025-06-18" | "2025-11-25"
                    )
                })
                .unwrap_or_else(|| "2025-06-18".into());
            format!(
                r#"{{"protocolVersion":"{version}","capabilities":{{"tools":{{}}}},"serverInfo":{{"name":"touchstone","version":"{}"}}}}"#,
                env!("CARGO_PKG_VERSION")
            )
        }
        "ping" => "{}".into(),
        "tools/list" => format!(r#"{{"tools":{}}}"#, super::tools()),
        "tools/call" => {
            let p = params.ok_or_else(|| bad("missing tool parameters"))?;
            p.check(&["name", "arguments", "_meta"])?;
            let args = p.get("arguments").ok_or_else(|| bad("missing arguments"))?;
            let (error, text) = match super::invoke(
                &p.need("name")?,
                json::raw(args),
                &format!("MCP-Request: {id}\n"),
            ) {
                Ok(output) => (false, output),
                Err(e) => (true, e.to_string()),
            };
            format!(
                r#"{{"isError":{error},"content":[{{"type":"text","text":{}}}]}}"#,
                quote(&text)
            )
        }
        _ => {
            return Ok(Some(format!(
                r#"{{"jsonrpc":"2.0","id":{id},"error":{{"code":-32601,"message":"Unknown method"}}}}"#
            )));
        }
    };
    Ok(Some(format!(
        r#"{{"jsonrpc":"2.0","id":{id},"result":{result}}}"#
    )))
}

pub fn serve() -> Result<()> {
    let mut out = io::stdout().lock();
    loop {
        let mut line = String::new();
        if io::stdin().read_line(&mut line)? == 0 {
            return Ok(());
        }
        if !line.ends_with('\n') {
            return Err(bad("incomplete MCP request"));
        }
        match response(&line) {
            Ok(None) => continue,
            Ok(Some(reply)) => writeln!(out, "{reply}")?,
            Err(e) => writeln!(
                out,
                r#"{{"jsonrpc":"2.0","id":null,"error":{{"code":-32600,"message":{}}}}}"#,
                quote(&e.to_string())
            )?,
        }
        out.flush()?;
    }
}
