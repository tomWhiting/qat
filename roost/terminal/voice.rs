//! The terminal chooses speech helpers. The host and provider never open a
//! microphone, parse a speech protocol or receive dictation before submission.
use std::env;
use std::io;
use std::os::unix::process::CommandExt;
use std::process::Command;

#[derive(Clone, Copy, Default, PartialEq)]
pub enum Voice {
    #[default]
    Local,
    Speech,
    Private,
    Shared,
}

pub const USAGE: &str = "/voice local | voicecore | private | shared";

impl Voice {
    pub const MODES: &[(&str, Self)] = &[
        ("local", Self::Local),
        ("voicecore", Self::Speech),
        ("private", Self::Private),
        ("shared", Self::Shared),
    ];

    pub fn parse(mode: &str) -> Option<Self> {
        Self::MODES
            .iter()
            .find_map(|&(name, value)| (mode == name).then_some(value))
    }
    pub fn badge(self) -> &'static str {
        // The environment is fixed for the lifetime of a terminal. Avoid
        // a lookup per frame and never mark an override as a private mic.
        static CUSTOM: std::sync::OnceLock<(bool, bool)> = std::sync::OnceLock::new();
        if self == Self::Local {
            return "";
        }
        let &(read, dictate) = CUSTOM.get_or_init(|| {
            (
                env::var_os("ROOST_TTS").is_some(),
                env::var_os("ROOST_STT").is_some(),
            )
        });
        match self {
            Self::Local => "",
            Self::Speech if read => "TTS override",
            Self::Speech => "VC read",
            _ if dictate => "STT override",
            Self::Private => "private mic",
            Self::Shared => "SHARED mic",
        }
    }
    pub fn labels(self) -> [&'static str; 3] {
        let read = env::var_os("ROOST_TTS");
        let dictate = env::var_os("ROOST_STT");
        if self == Self::Local && read.is_none() && dictate.is_none() {
            return ["Local helpers", " · ", "local read and dictation"];
        }
        let speech = match read {
            Some(path) if path.is_empty() => "speech off",
            Some(_) => "custom ROOST_TTS",
            None if self == Self::Local => "local read",
            None => "VoiceCore read",
        };
        let input = match dictate {
            Some(path) if path.is_empty() => "dictation off",
            Some(_) => "custom ROOST_STT",
            None => match self {
                Self::Local | Self::Speech => "local dictation",
                Self::Private => "private dictation",
                Self::Shared => "SHARED dictation",
            },
        };
        [speech, " · ", input]
    }
    pub fn from_flag(s: &str) -> Option<Self> {
        match s {
            "--voicecore" => Some(Self::Speech),
            "--voicecore-private" => Some(Self::Private),
            "--voicecore-shared" => Some(Self::Shared),
            _ => None,
        }
    }
    fn helper(self) -> io::Result<Command> {
        let path = env::current_exe()?
            .canonicalize()?
            .with_file_name("roost-voicecore");
        if !path.is_file() {
            return Err(io::Error::other("Build plugins/voicecore beside Roost"));
        }
        let mut c = Command::new(path);
        c.env(
            "ROOST_VOICECORE",
            if self == Self::Shared {
                "shared"
            } else {
                "private"
            },
        );
        Ok(c)
    }

    // Explicit per-direction settings always win, including a disabled helper.
    pub fn command(self, input: bool) -> io::Result<(Command, bool)> {
        let key = if input { "ROOST_STT" } else { "ROOST_TTS" };
        if let Some(path) = env::var_os(key) {
            if path.is_empty() {
                return Err(io::Error::other(if input {
                    "Dictation disabled by ROOST_STT"
                } else {
                    "Speech disabled by ROOST_TTS"
                }));
            }
            return Ok((Command::new(path), false));
        }
        if self != Self::Local && (!input || self != Self::Speech) {
            let mut cmd = self.helper()?;
            cmd.arg(if input { "dictate" } else { "read" });
            return Ok((cmd, true));
        }
        if input {
            let path = env::current_exe()?
                .canonicalize()?
                .with_file_name("roost-dictate");
            if !path.is_file() {
                return Err(io::Error::other("Set ROOST_STT or build plugins/dictate"));
            }
            return Ok((Command::new(path), false));
        }
        Ok((Command::new("/usr/bin/say"), false))
    }
}

pub fn inspect(mut args: impl Iterator<Item = impl AsRef<str>>) -> io::Result<()> {
    let op = args.next();
    let op = op.as_ref().map(AsRef::as_ref).unwrap_or("");
    if matches!(op, "" | "-h" | "--help" | "help") && args.next().is_none() {
        println!(
            "Ctrl-W then r reads or stops. Ctrl-W then d dictates or finishes. Esc cancels.
  /voice local       local helpers (default)
  /voice voicecore   VoiceCore speech, on-device dictation
  /voice shared      VoiceCore speech and shared dictation (audio may be journalled)
  /voice private     require the private recognition route
ROOST_TTS and ROOST_STT override their respective helpers.
  roost voice voices
  roost voice check [--shared]    service handshake only
  roost voice verify [--shared]   fixed test sentence, no mic or speakers"
        );
        return Ok(());
    }
    let mode = match args.next().as_ref().map(AsRef::as_ref) {
        None => Voice::Private,
        Some("--shared") if op != "voices" => Voice::Shared,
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
    Err(mode.helper()?.arg(op).exec())
}
