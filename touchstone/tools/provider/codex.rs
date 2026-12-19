//! Keep the same Codex thread for a conversation. Touchstone supplies
//! the context and dispatches its four dynamic tools in the project.
use super::{Request, frames::Frames};
use crate::{Fields, Result, Value, bad, object, quote, raw};
use std::{
    collections::HashSet,
    env,
    io::Write,
    process::{ChildStdin, Command, Stdio},
};

// Disable app-server additions for this thread only.
const CONFIG: &str = concat!(
    r#"{"project_doc_max_bytes":0,"include_environment_context":false,"#,
    r#""include_collaboration_mode_instructions":false,"include_apps_instructions":false,"#,
    r#""include_permissions_instructions":false,"agents":{"enabled":false},"#,
    r#""tools":{"update_plan":{"enabled":false},"experimental_request_user_input":{"enabled":false}},"#,
    r#""web_search":"disabled","skills":{"include_instructions":false},"#,
    r#""features":{"shell_tool":false,"view_image":false,"goals":false,"image_generation":false,"#,
    r#""apps":false,"multi_agent":false,"multi_agent_v2":false,"code_mode":false,"#,
    r#""code_mode_only":false,"plugins":false,"memories":false,"tool_search":false,"hooks":false}}"#
);

pub(super) fn initialize(out: &mut ChildStdin) -> Result<()> {
    writeln!(
        out,
        r#"{{"id":1,"method":"initialize","params":{{"clientInfo":{{"name":"touchstone","version":"0.1"}},"capabilities":{{"experimentalApi":true}}}}}}"#
    )
}

pub(super) fn command() -> Result<Command> {
    let executable = match env::var_os("TOUCHSTONE_CODEX") {
        Some(path) => path,
        None => crate::profile::setting("codex_command")?.map_or_else(|| "cdx".into(), Into::into),
    };
    let mut cmd = Command::new(executable);
    cmd.arg("app-server");
    Ok(cmd)
}

// Model metadata overrides the feature switches. Keep the provider's real
// context limits, reasoning settings and model IDs, but supply our own tools.
fn direct_models(server: &Command) -> Result<String> {
    let out = Command::new(server.get_program())
        .args(["debug", "models"])
        .output()?;
    if !out.status.success() {
        return Err(bad("Codex could not export its model catalog"));
    }
    let source = std::str::from_utf8(&out.stdout).map_err(|_| bad("invalid Codex catalog"))?;
    let list = object(source)?
        .get("models")
        .ok_or_else(|| bad("missing Codex models"))?;
    let mut models = Vec::new();
    for model in list.children() {
        let mut fields = Vec::new();
        for field in model.value.children() {
            let key = field.key.ok_or_else(|| bad("invalid model property"))?;
            if [
                "model_messages",
                "base_instructions",
                "tool_mode",
                "apply_patch_tool_type",
                "experimental_supported_tools",
                "multi_agent_version",
                "deferred_message_user_tools",
            ]
            .iter()
            .any(|k| key.equals_str(k))
            {
                continue;
            }
            fields.push(format!("{}:{}", raw(key), raw(field.value)));
        }
        fields.push(
            r#""tool_mode":"direct","base_instructions":"","experimental_supported_tools":[]"#
                .into(),
        );
        models.push(format!("{{{}}}", fields.join(",")));
    }
    if models.is_empty() {
        return Err(bad("empty Codex catalog"));
    }
    Ok(format!(r#"{{"models":[{}]}}"#, models.join(",")))
}

pub(super) fn run(request: &Request<'_>) -> Result<String> {
    if !request.tools {
        return Err(bad("Codex app-server cannot guarantee a tool-free profile"));
    }
    let server = command()?;
    let catalog = direct_models(&server)?;
    let path = crate::history()?
        .git_dir()
        .join(format!("ts-models-{}.json", std::process::id()));
    let name = quote(path.to_str().ok_or_else(|| bad("invalid model path"))?);
    let mut file = std::fs::File::create_new(&path)?;
    let result = file
        .write_all(catalog.as_bytes())
        .and_then(|()| serve(request, server, &name));
    let _ = std::fs::remove_file(path);
    result
}

fn serve(request: &Request<'_>, mut server: Command, catalog: &str) -> Result<String> {
    let mut child = server
        .arg("-c")
        .arg(format!("model_catalog_json={catalog}"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| bad(&format!("cannot start Codex app-server: {e}")))?;
    let result = exchange(
        request,
        child.stdin.take().expect("piped stdin"),
        &Frames::read(child.stdout.take().expect("piped stdout")),
    );
    let _ = child.kill();
    child.wait()?;
    result
}

#[derive(Default)]
struct Turn {
    thread: String,
    id: String,
    calls: HashSet<String>,
    // Deltas carry an item ID but only the message itself carries its phase.
    message: Option<(String, bool)>,
    answer: String,
}

impl Turn {
    fn matches(&self, p: Value<'_>) -> bool {
        !self.id.is_empty()
            && p.get("threadId")
                .is_some_and(|v| v.equals_str(&self.thread))
            && p.get("turnId").is_some_and(|v| v.equals_str(&self.id))
    }

    fn tool(&mut self, p: Value<'_>) -> Result<String> {
        if !self.matches(p) || p.get("namespace").is_some_and(|v| raw(v) != "null") {
            return Err(bad("foreign Codex tool request"));
        }
        let call = p.need("callId")?;
        if !self.calls.insert(call.clone()) {
            return Err(bad("repeated or excessive Codex tool call"));
        }
        let args = p
            .get("arguments")
            .ok_or_else(|| bad("missing tool arguments"))?;
        super::invoke(
            &p.need("tool")?,
            raw(args),
            &format!("Codex-Call: {}\n", quote(&call)),
        )
    }

    fn respond(
        &mut self,
        out: &mut ChildStdin,
        id: &str,
        method: &str,
        p: Value<'_>,
    ) -> Result<()> {
        let result = match method {
            "item/tool/call" => {
                let reply = self.tool(p);
                let success = reply.is_ok();
                let text = quote(&reply.unwrap_or_else(|e| e.to_string()));
                format!(
                    r#"{{"success":{success},"contentItems":[{{"type":"inputText","text":{text}}}]}}"#
                )
            }
            "item/commandExecution/requestApproval" | "item/fileChange/requestApproval" => {
                String::from(r#"{"decision":"decline"}"#)
            }
            _ => {
                return writeln!(
                    out,
                    r#"{{"id":{id},"error":{{"code":-32601,"message":"unsupported Codex request"}}}}"#
                );
            }
        };
        writeln!(out, r#"{{"id":{id},"result":{result}}}"#)
    }

    fn notification(&mut self, method: &str, p: Value<'_>, persistent: bool) -> Result<bool> {
        match method {
            "item/started" if persistent && self.matches(p) => {
                if let Some(item) = p.get("item")
                    && item
                        .get("type")
                        .is_some_and(|v| v.equals_str("agentMessage"))
                {
                    self.message = Some((item.need("id").unwrap_or_default(), reply_phase(item)));
                }
            }
            "item/completed" if self.matches(p) => {
                let item = p.get("item").ok_or_else(|| bad("missing Codex item"))?;
                if item
                    .get("type")
                    .is_some_and(|v| v.equals_str("agentMessage"))
                    && reply_phase(item)
                {
                    self.answer = item.need("text")?;
                }
            }
            "item/agentMessage/delta" if persistent && self.matches(p) => {
                if let Some((id, reply)) = &self.message
                    && (!reply || !p.get("itemId").is_some_and(|v| v.equals_str(id)))
                {
                    return Ok(false);
                }
                // Forward the quoted string without collecting a second answer.
                if let Some(delta) = p.get("delta").filter(|v| v.decode(|_, _| {}).is_ok()) {
                    writeln!(std::io::stdout().lock(), r#"{{"delta":{}}}"#, raw(delta))?;
                }
            }
            "turn/completed" if !self.id.is_empty() && p.need("threadId")? == self.thread => {
                let t = p.get("turn").ok_or_else(|| bad("missing Codex turn"))?;
                if t.need("id")? != self.id {
                    return Ok(false);
                }
                let status = t.need("status")?;
                if status != "completed" {
                    let message = t
                        .get("error")
                        .and_then(|e| e.need("message").ok())
                        .unwrap_or_default();
                    return Err(bad(&format!("Codex turn {status}: {message}")));
                }
                if self.answer.is_empty() {
                    return Err(bad("Codex completed without an answer"));
                }
                return Ok(true);
            }
            "error" if self.matches(p) && p.get("willRetry").is_none_or(|v| raw(v) != "true") => {
                return Err(rpc_error(p));
            }
            _ => (),
        }
        Ok(false)
    }
}

fn reply_phase(item: Value<'_>) -> bool {
    item.get("phase")
        .is_none_or(|v| raw(v) == "null" || v.equals_str("final_answer"))
}

fn rpc_error(message: Value<'_>) -> std::io::Error {
    let detail = message
        .get("error")
        .and_then(|e| e.need("message").ok())
        .unwrap_or_else(|| "unknown error".into());
    bad(&format!("Codex app-server: {detail}"))
}

// App-server merges maps. An empty map would inherit the user's MCP servers.
fn thread_config(result: Value<'_>) -> Result<String> {
    let config = result
        .get("config")
        .ok_or_else(|| bad("missing Codex config"))?;
    let mut disabled = Vec::new();
    if let Some(servers) = config.get("mcp_servers") {
        for entry in servers.children() {
            let name = entry.key.ok_or_else(|| bad("invalid MCP config"))?;
            disabled.push(format!(r#"{}:{{"enabled":false}}"#, raw(name)));
        }
    }
    Ok(format!(
        r#"{{"mcp_servers":{{{}}},{}"#,
        disabled.join(","),
        &CONFIG[1..]
    ))
}

fn exchange(request: &Request<'_>, mut out: ChildStdin, rx: &Frames) -> Result<String> {
    let mut turn = Turn::default();
    let mut model_id = None;
    let cwd = env::current_dir()?;
    let cwd = quote(cwd.to_str().ok_or_else(|| bad("invalid project path"))?);
    initialize(&mut out)?;
    let mut expected = 1;
    loop {
        let line = rx
            .next()?
            .ok_or_else(|| bad("Codex closed before completion, check history before retrying"))?;
        let message = object(&line)?;
        let id = message.get("id").map(raw);
        if let Some(method) = message.text("method")? {
            let p = message.get("params").unwrap_or(message);
            if let Some(id) = id {
                turn.respond(&mut out, id, &method, p)?;
            } else if turn.notification(&method, p, request.persistent)? {
                let Some(next) = super::next(request, &turn.answer, model_id.as_deref())? else {
                    return Ok(turn.answer);
                };
                let (thread, prompt) = (quote(&turn.thread), quote(&next));
                turn.calls.clear();
                turn.id.clear();
                turn.message = None;
                turn.answer.clear();
                expected = 3;
                writeln!(
                    out,
                    r#"{{"id":3,"method":"turn/start","params":{{"threadId":{thread},"input":[{{"type":"text","text":{prompt}}}]}}}}"#
                )?;
            }
            continue;
        }
        if id.and_then(|s| s.parse::<u8>().ok()) != Some(expected) {
            return Err(bad("unexpected Codex response ID"));
        }
        if message.get("error").is_some() {
            let error = rpc_error(message);
            // No prompt has crossed the wire until turn/start.
            if expected < 3 {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::ConnectionRefused,
                    error,
                ));
            }
            return Err(error);
        }
        let result = message
            .get("result")
            .ok_or_else(|| bad("missing Codex result"))?;
        match expected {
            1 => {
                writeln!(out, r#"{{"method":"initialized","params":{{}}}}"#)?;
                writeln!(
                    out,
                    r#"{{"id":0,"method":"config/read","params":{{"cwd":{cwd}}}}}"#
                )?;
                expected = 0;
                continue;
            }
            0 => {
                let config = thread_config(result)?;
                let system = quote(request.system);
                let model = request.model.map_or_else(|| String::from("null"), quote);
                let tools = super::tools();
                writeln!(
                    out,
                    r#"{{"id":2,"method":"thread/start","params":{{"ephemeral":true,"environments":[],"sandbox":"read-only","approvalPolicy":"on-request","cwd":{cwd},"model":{model},"baseInstructions":{system},"developerInstructions":"","config":{config},"dynamicTools":{tools}}}}}"#
                )?;
                expected = 2;
                continue;
            }
            2 => {
                model_id = result.text("model")?;
                turn.thread = result
                    .get("thread")
                    .ok_or_else(|| bad("missing Codex thread"))?
                    .need("id")?;
                let thread = quote(&turn.thread);
                let context = if request.context.is_empty() {
                    String::new()
                } else {
                    let prior = quote(request.context);
                    format!(r#"{{"type":"text","text":{prior}}},"#)
                };
                let prompt = quote(request.prompt);
                writeln!(
                    out,
                    r#"{{"id":3,"method":"turn/start","params":{{"threadId":{thread},"input":[{context}{{"type":"text","text":{prompt}}}]}}}}"#
                )?;
            }
            3 => {
                turn.id = result
                    .get("turn")
                    .ok_or_else(|| bad("missing Codex turn"))?
                    .need("id")?;
            }
            _ => return Err(bad("unexpected Codex response")),
        }
        expected += 1;
    }
}
