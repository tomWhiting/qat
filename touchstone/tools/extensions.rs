//! Explicit local extensions only. The caller trusts the home and its writers:
//! checking for symlinks is not protection against concurrent file replacement.
//! Discovery checks names and mode bits only. Dispatch also reads the first
//! four bytes: `#!/` (optionally one space or tab after `#!`), ELF, Mach-O
//! or a universal binary. The OS decides whether the file can actually run.

#[cfg(not(unix))]
pub fn run(_: impl Iterator<Item = std::ffi::OsString>) -> crate::Result<String> {
    Err(std::io::ErrorKind::Unsupported.into())
}

#[cfg(unix)]
pub use unix::run;

#[cfg(unix)]
mod unix {
    use crate::{Result, bad};
    use std::{
        env, fs,
        io::{ErrorKind, Read},
        os::unix::{fs::PermissionsExt, process::CommandExt},
        path::Path,
        process::Command,
    };

    const MAX_ENTRIES: usize = 256;
    const MAX_NAME: usize = 64;

    fn valid(name: &str) -> bool {
        let mut bytes = name.bytes();
        name.len() <= MAX_NAME
            && bytes.next().is_some_and(|b| b.is_ascii_alphanumeric())
            && bytes.all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
    }

    fn executable(meta: &fs::Metadata) -> bool {
        meta.is_file() && meta.permissions().mode() & 0o111 != 0
    }

    // CommandExt::exec can use execvp, which runs plain text through /bin/sh
    // on ENOEXEC. Require a shebang or native image before handing it the path.
    // This checks the format marker, not the validity of a trusted binary.
    fn check_format(path: &Path) -> Result<()> {
        let mut magic = [0; 4];
        fs::File::open(path)?.read_exact(&mut magic)?;
        if matches!(
            magic,
            [b'#', b'!', b'/', _] | [b'#', b'!', b' ' | b'\t', b'/']
        ) || &magic == b"\x7fELF"
            || matches!(u32::from_ne_bytes(magic), 0xfeed_face | 0xfeed_facf)
            || matches!(u32::from_be_bytes(magic), 0xcafe_babe | 0xcafe_babf)
        {
            return Ok(());
        }
        Err(bad(
            "expected a script with an absolute #! interpreter or a native executable",
        ))
    }

    fn list(dir: &Path) -> Result<String> {
        // Count even unusable entries. Sorting holds at most 256 names of 64 bytes.
        let mut names = Vec::new();
        for (index, entry) in fs::read_dir(dir)?.enumerate() {
            if index == MAX_ENTRIES {
                return Err(bad(&format!(
                    "extensions directory exceeds {MAX_ENTRIES} entries"
                )));
            }
            let entry = entry?;
            // DirEntry::metadata does not follow symlinks.
            if let Ok(name) = entry.file_name().into_string()
                && valid(&name)
                && executable(&entry.metadata()?)
            {
                names.push(name);
            }
        }
        names.sort_unstable();
        Ok(names.join("\n"))
    }

    pub fn run(mut args: impl Iterator<Item = std::ffi::OsString>) -> Result<String> {
        let name = args.next();
        if name
            .as_deref()
            .is_some_and(|s| !s.to_str().is_some_and(valid))
        {
            return Err(bad(
                "invalid extension name: expected [A-Za-z0-9][A-Za-z0-9._-]{0,63}",
            ));
        }
        // As in ${TOUCHSTONE_HOME:-$HOME/.touchstone}, empty means unset.
        let home = touchstone_history::home(|key| env::var_os(key).filter(|v| !v.is_empty()))?;
        let dir = home.join("extensions");
        match dir.symlink_metadata() {
            Ok(meta) if meta.is_dir() => (),
            Ok(_) => return Err(bad("expected a real extensions directory")),
            Err(e) if e.kind() == ErrorKind::NotFound && name.is_none() => return Ok(String::new()),
            Err(e) => return Err(e),
        }
        let Some(name) = name else {
            return list(&dir);
        };
        let path = dir.join(name);
        if !executable(&path.symlink_metadata()?) {
            return Err(bad("expected an executable regular extension file"));
        }
        check_format(&path)?;
        Err(Command::new(path)
            .args(args)
            .env("LONGHAND", env::current_exe()?)
            .exec())
    }
}
