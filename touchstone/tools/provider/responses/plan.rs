//! Touchstone owns its `ChatGPT` grant. Only the native helper handles sign-in
//! and refresh. The picker reads the public model list without opening a grant.
use crate::Result;
use responses_sdk::{
    Connect, Duplex, Json, Request, Transport,
    rt::{Response, TransportError, TransportErrorKind},
};
use std::{
    fs,
    io::{self, Read},
    os::unix::fs::MetadataExt,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

fn folder() -> Result<PathBuf> {
    Ok(crate::profile::home()?.join("chatgpt"))
}

fn sign_in() -> io::Error {
    io::Error::new(
        io::ErrorKind::ConnectionRefused,
        "Run longhand login to sign in with ChatGPT for Longhand.",
    )
}

#[cfg(feature = "responses-fixture")]
fn helper(_: &str) -> Result<()> {
    Err(sign_in())
}

// Keep ts relocatable. Only materialise the bundled helper for the duration
// of an explicit login or refresh, with no secret in argv, stdout or env.
#[cfg(not(feature = "responses-fixture"))]
fn helper(action: &str) -> Result<()> {
    run_helper(action, &folder()?)
}

#[cfg(not(feature = "responses-fixture"))]
fn run_helper(action: &str, dir: &std::path::Path) -> Result<()> {
    use std::{
        io::Write,
        os::unix::fs::{DirBuilderExt, OpenOptionsExt},
        process::Command,
    };
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)?;
    let meta = dir.symlink_metadata()?;
    if !meta.is_dir() || meta.mode() & 0o077 != 0 {
        return Err(sign_in());
    }
    let path = dir.join(format!("login-{}", std::process::id()));
    let mut executable = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o700)
        .open(&path)?;
    let result = (|| {
        executable.write_all(include_bytes!(concat!(env!("OUT_DIR"), "/ts-chatgpt")))?;
        drop(executable);
        if Command::new(&path).arg(action).arg(dir).status()?.success() {
            Ok(())
        } else {
            Err(sign_in())
        }
    })();
    fs::remove_file(path)?;
    result
}

pub fn login() -> Result<String> {
    helper("--login")?;
    Ok("Signed in with ChatGPT. Choose a Responses model in /model.".into())
}

fn read(name: &str) -> Result<Json> {
    let path = folder()?.join(name);
    let meta = path.symlink_metadata()?;
    if !meta.is_file() || (name == "session.json" && meta.mode() & 0o077 != 0) {
        return Err(sign_in());
    }
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take(256 * 1024 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > 256 * 1024 {
        return Err(sign_in());
    }
    Json::parse(&bytes).map_err(|_| sign_in())
}

pub fn models() -> Vec<(String, String)> {
    let Ok(Json::Array(rows)) = read("models.json") else {
        return Vec::new();
    };
    rows.iter()
        .filter_map(|row| {
            let id = row.get("slug")?.as_str()?;
            let title = row.get("display_name")?.as_str()?;
            (row.get("visibility")?.as_str()? == "list"
                && super::super::catalog::valid_id(id)
                && !title.chars().any(char::is_control))
            .then(|| (id.into(), title.into()))
        })
        .collect()
}

fn access() -> Result<String> {
    for attempt in 0..2 {
        let grant = read("session.json").map_err(|_| sign_in())?;
        let token = grant
            .get("access")
            .and_then(Json::as_str)
            .ok_or_else(sign_in)?;
        let scope = grant
            .get("scope")
            .and_then(Json::as_str)
            .ok_or_else(sign_in)?;
        let Some(Json::Number(exp)) = grant.get("expires") else {
            return Err(sign_in());
        };
        let expires = exp.as_u64().ok_or_else(sign_in)?;
        if !scope
            .split_ascii_whitespace()
            .any(|s| s == "chatgpt.tokens.use.direct")
            || token.is_empty()
            || !token.bytes().all(|b| b.is_ascii_graphic())
        {
            return Err(sign_in());
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| sign_in())?
            .as_secs();
        if expires > now + 150 || (attempt == 1 && expires > now) {
            return Ok(format!("Bearer {token}"));
        }
        if attempt == 0 {
            helper("--refresh")?;
        }
    }
    Err(sign_in())
}

pub(super) struct Plan<T> {
    inner: T,
    first: Option<String>,
}

impl<T> Plan<T> {
    pub(super) fn new(inner: T) -> Result<Self> {
        Ok(Self {
            inner,
            first: Some(access()?),
        })
    }

    fn authorize(
        &mut self,
        request: &mut Request,
        target: &str,
    ) -> std::result::Result<(), TransportError> {
        let denied = || TransportError {
            kind: TransportErrorKind::Other,
            message: "ChatGPT authorization unavailable".into(),
        };
        if request.url != target {
            return Err(denied());
        }
        let bearer = self
            .first
            .take()
            .map_or_else(access, Ok)
            .map_err(|_| denied())?;
        request.headers.push(("Authorization".into(), bearer));
        Ok(())
    }
}

impl<T: Transport> Transport for Plan<T> {
    fn send(&mut self, mut request: Request) -> std::result::Result<Response, TransportError> {
        self.authorize(&mut request, "https://api.openai.com/v1/responses")?;
        let mut response = self.inner.send(request)?;
        // Plan SSE may arrive without a media type. Preserve declared types and errors.
        if response.status == 200 && response.header("content-type").is_none() {
            response
                .headers
                .push(("Content-Type".into(), "text/event-stream".into()));
        }
        Ok(response)
    }
}

impl<T: Connect> Connect for Plan<T> {
    fn connect(
        &mut self,
        mut request: Request,
    ) -> std::result::Result<Box<dyn Duplex>, TransportError> {
        self.authorize(&mut request, "wss://api.openai.com/v1/responses")?;
        self.inner.connect(request)
    }
}

// Exercise the actual bundled Swift reader, lock and cleanup. A fresh grant
// takes the local fast path, with neither a browser nor a token exchange.
#[cfg(all(test, not(feature = "responses-fixture")))]
#[test]
fn native_helper_recognises_a_fresh_grant() -> Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    let dir = std::path::Path::new(env!("OUT_DIR")).join(format!("chatgpt-{}", std::process::id()));
    fs::DirBuilder::new().mode(0o700).create(&dir)?;
    let grant = r#"{"client":"test","subject":"example","access":"offline","refresh":"offline","identity":"offline","scope":"chatgpt.tokens.use.direct","expires":4102444800}"#;
    let file = dir.join("session.json");
    fs::write(&file, grant)?;
    let result = run_helper("--refresh", &dir);
    assert_eq!(fs::read_to_string(file)?, grant);
    assert!(dir.join("refresh.lock").is_file());
    assert_eq!(fs::read_dir(&dir)?.count(), 2);
    fs::remove_dir_all(dir)?;
    result
}
