//! One explicit KKS text take. Keep capture and vocabulary in the KKS worker.
#![forbid(unsafe_code)]
use lodestone_json::Value;
use roost_plugins::{json::Json, lines};
use std::{
    env,
    io::{self, IsTerminal, Read, Write},
    process::{Command, Stdio},
};

fn main() -> io::Result<()> {
    if io::stdin().is_terminal()
        || io::stdout().is_terminal()
        || env::var("ROOST_STT_STREAM").as_deref() != Ok("1")
    {
        return Err(io::Error::other("Start from the Roost dictation command"));
    }
    let worker = env::var_os("ROOST_KKS_WORKER").ok_or_else(|| {
        io::Error::other("Set ROOST_KKS_WORKER to the KKS Dictate kks-recent helper")
    })?;
    let mut cmd = Command::new(worker);
    cmd.arg("--desktop-worker")
        .env("KKS_VOICE_CHANNELS", "text")
        .env_remove("KKS_CONSENTED_VOICES");
    for key in ["ROOST_THREAD", "ROOST_ITEM", "ROOST_SLOT", "ROOST_TURN"] {
        cmd.env_remove(key);
    }
    match env::var_os("ROOST_KKS_BACKEND")
        .as_deref()
        .map(|v| v.to_str())
    {
        None | Some(Some("local")) => {
            cmd.env("KKS_DICTATION", "local")
                .env_remove("KKS_VOICE_TUNNEL_PORT");
        }
        Some(Some("remote")) => {
            cmd.env("KKS_DICTATION", "remote").env(
                "KKS_VOICE_TUNNEL_PORT",
                env::var_os("KKS_VOICE_TUNNEL_PORT").unwrap_or_else(|| "47443".into()),
            );
        }
        _ => return Err(io::Error::other("ROOST_KKS_BACKEND needs local or remote")),
    }
    let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
    let response = (|| {
        let mut control = child.stdin.take().unwrap();
        control.write_all(b"m")?;
        // Closing this pipe also releases capture if Roost kills the adapter.
        std::thread::spawn(move || {
            let mut key = [0];
            if io::stdin().read_exact(&mut key).is_ok() && key[0] == b'\n' {
                let _ = control.write_all(b"s");
            }
        });
        let mut final_text = None;
        lines(
            io::BufReader::new(child.stdout.take().unwrap()),
            4 << 20,
            |line| {
                let row = Value::parse(line.as_bytes())
                    .map_err(|_| io::Error::other("Invalid KKS frame"))?;
                let kind = row.text("kind");
                match kind.as_str() {
                    "error" => return Err(io::Error::other(row.text("text"))),
                    "draft" | "final" if final_text.is_none() => {}
                    "pcm" | "" | "draft" | "final" => {
                        return Err(io::Error::other("Unexpected KKS worker event"));
                    }
                    // KKS can add status, device or signal information. Only
                    // cumulative text snapshots belong in the user's draft.
                    _ => return Ok(()),
                }
                if !row.get("text").is_some_and(|v| v.raw().starts_with(b"\"")) {
                    return Err(io::Error::other("Missing KKS text"));
                }
                let text = row.text("text");
                if text.len() > 128 * 1024 || text.contains('\0') {
                    return Err(io::Error::other("Invalid or oversized KKS dictation"));
                }
                if kind == "draft" {
                    let mut out = io::stdout().lock();
                    out.write_all(text.as_bytes())?;
                    out.write_all(&[0])?;
                    out.flush()?;
                } else {
                    final_text = Some(text);
                }
                Ok(())
            },
        )?;
        final_text.ok_or_else(|| io::Error::other("KKS exited without final text"))
    })();
    if response.is_err() {
        let _ = child.kill();
    }
    let status = child.wait()?;
    let words = response?;
    if !status.success() {
        return Err(io::Error::other("KKS worker failed"));
    }
    io::stdout().write_all(words.as_bytes())
}
