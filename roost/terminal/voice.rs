//! The terminal chooses speech helpers. The host and provider never open a
//! microphone, parse a speech protocol or receive dictation before submission.
use std::env;
use std::io;
use std::os::unix::process::CommandExt;
use std::process::Command;

#[derive(Clone, Copy, Default, PartialEq)]
enum Mic {
    #[default]
    Local,
    Private,
    Shared,
}

#[derive(Clone, Copy, Default, PartialEq)]
pub struct Voice {
    remote_read: bool,
    mic: Mic,
}

pub struct Choice {
    pub id: &'static str,
    pub title: &'static str,
    pub about: &'static str,
    pub active: bool,
}

pub const USAGE: &str =
    "/voice to choose · /voice read local|voicecore · /voice mic local|private|shared";
pub const SHARED_WARNING: &str = "VoiceCore may log shared audio · /voice mic shared confirm";

#[expect(
    clippy::disallowed_types,
    reason = "one selected voice setting at launch or helper start"
)]
fn setting(key: &str) -> Option<String> {
    use crate::json::Json;
    let exe = env::current_exe().ok()?.canonicalize().ok()?;
    let bytes = std::fs::read(exe.with_file_name("roost-voicecore.json")).ok()?;
    let value = lodestone_json::Value::parse(&bytes).ok()?.text(key);
    (!value.is_empty()).then_some(value)
}

impl Voice {
    /// An address alone never opts a mic into streaming. Shared audio
    /// needs the same explicit confirmation as the in-session command.
    pub fn configured() -> Self {
        let mic = match setting("mic").as_deref() {
            Some("private") => Mic::Private,
            Some("shared confirm") => Mic::Shared,
            _ => Mic::Local,
        };
        Self {
            mic,
            remote_read: false,
        }
    }

    // Keep the old combined profiles as shortcuts. A single route change
    // must never opt the other direction into a network service.
    pub fn parse(mut self, mode: &str) -> Option<Self> {
        match mode {
            "local" => self = Self::default(),
            "voicecore" | "private" | "shared" | "shared confirm" => {
                self.remote_read = true;
                self.mic = match mode {
                    "voicecore" => Mic::Local,
                    "private" => Mic::Private,
                    _ => Mic::Shared,
                };
            }
            "read local" => self.remote_read = false,
            "read voicecore" => self.remote_read = true,
            "mic local" => self.mic = Mic::Local,
            "mic private" => self.mic = Mic::Private,
            "mic shared" | "mic shared confirm" => self.mic = Mic::Shared,
            _ => return None,
        }
        Some(self)
    }

    pub fn starts_remote_read(self, next: Self) -> bool {
        !self.remote_read && next.remote_read && env::var_os("ROOST_TTS").is_none()
    }

    pub fn starts_shared(self, next: Self) -> bool {
        self.mic != Mic::Shared && next.mic == Mic::Shared && env::var_os("ROOST_STT").is_none()
    }

    pub fn choices(self) -> impl Iterator<Item = Choice> {
        let [output, _, input] = self.labels();
        let read = env::var_os("ROOST_TTS").map(|_| output);
        let mic = env::var_os("ROOST_STT").map(|_| input);
        [
            ("read local", "local read", "Speak on this Mac", read),
            (
                "read voicecore",
                "VoiceCore read",
                "Send text to VoiceCore",
                read,
            ),
            ("mic local", "local dictation", "On-device recognition", mic),
            (
                "mic private",
                "VoiceCore dictation · private",
                "Requires private acknowledgement",
                mic,
            ),
            (
                "mic shared",
                "VoiceCore dictation · shared",
                "May log microphone audio",
                mic,
            ),
        ]
        .into_iter()
        .filter_map(move |(id, title, about, fixed)| {
            let active = self.parse(id) == Some(self);
            // A fixed route gets a single informational row. Never label
            // an external or disabled helper as a private microphone.
            if let Some(title) = fixed {
                return active.then_some(Choice {
                    id: "",
                    title,
                    about: "Change override and reattach",
                    active,
                });
            }
            Some(Choice {
                id,
                title,
                about,
                active,
            })
        })
    }

    pub fn badge(self) -> &'static str {
        // The environment is fixed for the lifetime of a terminal. Avoid
        // a lookup per frame and never mark an override as a private mic.
        static CUSTOM: std::sync::OnceLock<(bool, bool)> = std::sync::OnceLock::new();
        let &(read, dictate) = CUSTOM.get_or_init(|| {
            (
                env::var_os("ROOST_TTS").is_some(),
                env::var_os("ROOST_STT").is_some(),
            )
        });
        match self.mic {
            _ if dictate => "STT override",
            Mic::Private => "private mic",
            Mic::Shared => "SHARED mic",
            Mic::Local if read => "TTS override",
            Mic::Local if self.remote_read => "VC read",
            Mic::Local => "",
        }
    }
    pub fn labels(self) -> [&'static str; 3] {
        let read = env::var_os("ROOST_TTS");
        let dictate = env::var_os("ROOST_STT");
        if self == Self::default() && read.is_none() && dictate.is_none() {
            return ["Local helpers", " · ", "local read and dictation"];
        }
        let speech = match read {
            Some(path) if path.is_empty() => "speech off",
            Some(_) => "custom ROOST_TTS",
            None if !self.remote_read => "local read",
            None => "VoiceCore read",
        };
        let input = match dictate {
            Some(path) if path.is_empty() => "dictation off",
            Some(_) => "custom ROOST_STT",
            None => match self.mic {
                Mic::Local => "local dictation",
                Mic::Private => "private dictation",
                Mic::Shared => "SHARED dictation",
            },
        };
        [speech, " · ", input]
    }
    pub fn from_flag(s: &str) -> Option<Self> {
        Self::default().parse(match s {
            "--voicecore" => "voicecore",
            "--voicecore-private" => "private",
            "--voicecore-shared" => "shared",
            _ => return None,
        })
    }
    fn helper(mic: Mic) -> io::Result<Command> {
        let path = env::current_exe()?
            .canonicalize()?
            .with_file_name("roost-voicecore");
        if !path.is_file() {
            return Err(io::Error::other("Build plugins/voicecore beside Roost"));
        }
        let mut c = Command::new(path);
        if mic == Mic::Shared
            && env::var_os("ROOST_EARS").is_none()
            && let Some(origin) = setting("shared_ears")
        {
            c.env("ROOST_EARS", origin);
        }
        c.env(
            "ROOST_VOICECORE",
            if mic == Mic::Shared {
                "shared"
            } else {
                "private"
            },
        );
        Ok(c)
    }

    // Explicit per-direction settings always win, including a disabled helper.
    pub(crate) fn command(self, input: bool) -> io::Result<(Command, Route)> {
        let key = if input { "ROOST_STT" } else { "ROOST_TTS" };
        if let Some(path) = env::var_os(key) {
            if path.is_empty() {
                return Err(io::Error::other(if input {
                    "Dictation disabled by ROOST_STT"
                } else {
                    "Speech disabled by ROOST_TTS"
                }));
            }
            return Ok((Command::new(path), Route::Custom(key)));
        }
        if !input {
            if !self.remote_read {
                return Ok((Command::new("/usr/bin/say"), Route::Say));
            }
            let mut cmd = Self::helper(self.mic)?;
            cmd.arg("read");
            return Ok((cmd, Route::Read));
        }
        if self.mic == Mic::Local {
            let path = env::current_exe()?
                .canonicalize()?
                .with_file_name("roost-dictate");
            if !path.is_file() {
                return Err(io::Error::other("Set ROOST_STT or build plugins/dictate"));
            }
            return Ok((Command::new(path), Route::Local));
        }
        let mut cmd = Self::helper(self.mic)?;
        cmd.arg("dictate");
        Ok((
            cmd,
            if self.mic == Mic::Shared {
                Route::Shared
            } else {
                Route::Private
            },
        ))
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Route {
    Custom(&'static str),
    Say,
    Read,
    Local,
    Private,
    Shared,
}

impl Route {
    pub(crate) fn starting(self) -> Option<&'static str> {
        match self {
            Self::Read => Some("Preparing speech · ^W r stop"),
            Self::Local => Some("Starting local mic · Esc cancel"),
            Self::Private => Some("Connecting private microphone · Esc cancel"),
            Self::Shared => Some("SHARED · connecting · Esc cancel"),
            _ => None,
        }
    }

    #[expect(
        clippy::disallowed_macros,
        reason = "one short diagnostic for a failed speech helper"
    )]
    pub(crate) fn failed(self, cause: impl std::fmt::Display) -> io::Error {
        let (route, help) = match self {
            Self::Local => ("Local mic", "check mic and speech permissions"),
            Self::Private => ("Private VoiceCore", "roost voice mic-check --private"),
            Self::Shared => ("Shared VoiceCore", "roost voice mic-check --shared"),
            Self::Custom(key) => (key, "check helper and permissions"),
            Self::Say => ("Local read", "check /usr/bin/say"),
            Self::Read => ("VoiceCore read", "run roost voice voices"),
        };
        io::Error::other(format!("{route} ({cause}) · {help}"))
    }
}

pub fn inspect(mut args: impl Iterator<Item = impl AsRef<str>>) -> io::Result<()> {
    let op = args.next();
    let op = op.as_ref().map(AsRef::as_ref).unwrap_or("");
    if matches!(op, "" | "-h" | "--help" | "help") && args.next().is_none() {
        println!(
            "Ctrl-W then r reads or stops. Ctrl-W then d dictates or finishes. Esc cancels.
  /voice read local|voicecore       choose playback only
  /voice mic local|private|shared   choose input only
  /voice local       local helpers (default)
  /voice voicecore   VoiceCore speech, on-device dictation
  /voice shared confirm   VoiceCore speech and shared dictation (audio may be logged)
  /voice private     require the private recognition route
ROOST_TTS and ROOST_STT override their respective helpers.
  roost voice voices
  roost voice mic-check [--private|--shared]    check configured input only, no audio
  roost voice check [--shared]    service handshake only
  roost voice verify [--shared]   fixed test sentence, no mic or speakers"
        );
        return Ok(());
    }
    // Never launch an arbitrary STT command just to test it: a helper
    // may start recording as soon as it is executed.
    if op == "mic-check" {
        let mode = match (args.next().as_ref().map(AsRef::as_ref), args.next()) {
            (Some("--private"), None) => Mic::Private,
            (Some("--shared"), None) => Mic::Shared,
            (None, None) => {
                let configured = Voice::configured();
                match configured.command(true)?.1 {
                    Route::Custom(_) => {
                        println!("ROOST_STT override · custom helper not started");
                        return Ok(());
                    }
                    Route::Local => {
                        println!("Local dictation helper present · microphone not opened");
                        return Ok(());
                    }
                    _ => configured.mic,
                }
            }
            _ => {
                return Err(io::Error::other(
                    "Expected voice mic-check [--private|--shared]",
                ));
            }
        };
        return Err(Voice::helper(mode)?.arg(op).exec());
    }
    let mode = match args.next().as_ref().map(AsRef::as_ref) {
        None => Mic::Private,
        Some("--shared") if op != "voices" => Mic::Shared,
        _ => {
            return Err(io::Error::other(
                "Expected voice check|verify [--shared] or voice voices",
            ));
        }
    };
    if !matches!(op, "voices" | "check" | "verify") || args.next().is_some() {
        return Err(io::Error::other(
            "Expected voice check|verify [--shared] or voice voices",
        ));
    }
    Err(Voice::helper(mode)?.arg(op).exec())
}

#[test]
fn voice_profiles_match_independent_selections() {
    for (flag, mic) in [
        ("--voicecore", "mic local"),
        ("--voicecore-private", "mic private"),
        ("--voicecore-shared", "mic shared confirm"),
    ] {
        let expected = Voice::from_flag(flag).unwrap();
        let local_read = Voice::default().parse(mic).unwrap();
        assert!(local_read.parse("read voicecore") == Some(expected));
        assert!(expected.parse("read local") == Some(local_read));
        assert!(Voice::default().parse("voicecore").unwrap().parse(mic) == Some(expected));
    }
    for invalid in [
        "mic voicecore",
        "mic",
        "shared yes",
        "read private",
        "read shared",
    ] {
        assert!(Voice::default().parse(invalid).is_none());
    }
}
