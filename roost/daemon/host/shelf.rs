//! Where this host's rooms write the entries that leave their windows: one
//! file per conversation in a directory beside the socket that only the
//! host's user can enter. Those entries are conversation text, so the
//! files are private, and none outlives the host that wrote it.
//!
//! The directory is named after the whole socket file name. Roost makes
//! it, writes a marker in it and removes only what it wrote there. A path
//! of that name that Roost did not make is never used and never changed.
use crate::earlier::Log;
use std::fs::{self, DirBuilder, File};
use std::io::Write as _;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

/// The file that says a directory is a shelf, and what it holds.
const MARKER: &str = "roost-shelf";
const SIGN: &[u8] = b"Roost keeps the earlier entries of open conversations here.\n";

#[expect(clippy::disallowed_types, reason = "one directory path per host")]
pub(super) struct Shelf {
    dir: PathBuf,
    next: u64,
}

/// A name Roost gives a file here: a room's number, or that and `.keys`.
/// The number is written the one way Roost writes it, from one up with no
/// leading zero.
fn ours(name: &std::ffi::OsStr) -> bool {
    let Some(name) = name.to_str() else {
        return false;
    };
    let number = name.strip_suffix(".keys").unwrap_or(name);
    !number.starts_with('0')
        && number.bytes().all(|b| b.is_ascii_digit())
        && number.parse::<u64>().is_ok()
}

/// This process's user, as the system reports it.
fn user() -> Option<u32> {
    let id = std::process::Command::new("/usr/bin/id")
        .arg("-u")
        .output()
        .ok()
        .filter(|id| id.status.success())?;
    std::str::from_utf8(&id.stdout).ok()?.trim().parse().ok()
}

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    reason = "one short path per room and one refusal per host"
)]
impl Shelf {
    /// The directory for the host that listens at `socket`.
    fn path(socket: &Path) -> Option<PathBuf> {
        let mut name = socket.file_name()?.to_owned();
        name.push(".earlier");
        std::path::absolute(socket.with_file_name(name)).ok()
    }
    /// Whether `dir` is a shelf that Roost made for this user: a real
    /// directory of mode 0700 that the user owns, holding the marker as
    /// Roost wrote it. No link is followed to find out.
    fn proven(dir: &Path) -> bool {
        let Ok(meta) = dir.symlink_metadata() else {
            return false;
        };
        // Nothing is looked for inside anything but a real directory.
        if !meta.is_dir() {
            return false;
        }
        let marker = dir.join(MARKER);
        let Ok(mark) = marker.symlink_metadata() else {
            return false;
        };
        meta.mode() & 0o777 == 0o700
            && mark.is_file()
            && mark.len() == SIGN.len() as u64
            && user().is_some_and(|user| meta.uid() == user && mark.uid() == user)
            && fs::read(&marker).is_ok_and(|sign| sign == SIGN)
    }
    /// Remove the record files in a proven shelf. Anything else in it,
    /// whatever it is, is left alone.
    fn clear(dir: &Path) {
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            let plain = entry.file_type().is_ok_and(|kind| kind.is_file());
            if plain && ours(&entry.file_name()) {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
    /// The caller holds the host's lock, so record files in the shelf were
    /// left by a host that is gone, and they are removed before any room
    /// writes. A path of the shelf's name that is not a proven shelf is
    /// refused with nothing in it touched. The host then runs without one
    /// and its rooms keep their entries in memory.
    pub(super) fn beside(socket: &Path) -> Result<Self, String> {
        let dir = Self::path(socket).ok_or("The socket has no file name")?;
        let refused = || {
            format!(
                "{} is not a directory Roost made · earlier entries stay in memory until it is moved away",
                dir.display()
            )
        };
        if dir.symlink_metadata().is_ok() {
            if !Self::proven(&dir) {
                return Err(refused());
            }
            Self::clear(&dir);
            return Ok(Self { dir, next: 0 });
        }
        // `create` fails if anything has taken the name meanwhile, and
        // the marker is written only into the directory just made.
        DirBuilder::new()
            .mode(0o700)
            .create(&dir)
            .map_err(|_| refused())?;
        let made = File::options()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(dir.join(MARKER));
        match made {
            Ok(marker) if (&marker).write_all(SIGN).is_ok() => Ok(Self { dir, next: 0 }),
            made => {
                // Only a marker this call made is taken away again. The
                // directory goes if that leaves it empty.
                if made.is_ok() {
                    let _ = fs::remove_file(dir.join(MARKER));
                }
                let _ = fs::remove_dir(&dir);
                Err(refused())
            }
        }
    }
    /// The file for one more room. Nothing is created until it is needed.
    pub(super) fn log(&mut self) -> Option<Log> {
        self.next += 1;
        Log::at(self.dir.join(format!("{}", self.next)).to_str()?)
    }
}

impl Drop for Shelf {
    /// The host is stopping. Its record files go, then the marker, then
    /// the directory if nothing else was put in it.
    fn drop(&mut self) {
        if Self::proven(&self.dir) {
            Self::clear(&self.dir);
            let _ = fs::remove_file(self.dir.join(MARKER));
            let _ = fs::remove_dir(&self.dir);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn root(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("roost-shelf-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        root
    }
    fn mode(path: &Path) -> u32 {
        path.symlink_metadata().unwrap().permissions().mode() & 0o777
    }

    /// The directory and each file admit only their user. What a killed
    /// host left is removed when the next one starts, and a host that
    /// stops leaves nothing.
    #[test]
    fn the_files_are_private_and_none_outlives_its_host() {
        let root = root("private");
        let socket = root.join("host.sock");
        let dir = root.join("host.sock.earlier");
        let mut shelf = Shelf::beside(&socket).unwrap();
        assert_eq!(mode(&dir), 0o700);
        assert_eq!(mode(&dir.join(MARKER)), 0o600);
        // Another socket in the same place has a shelf of its own.
        let other = Shelf::beside(&root.join("host.other")).unwrap();
        assert!(root.join("host.other.earlier").is_dir());
        drop(other);
        assert!(!root.join("host.other.earlier").exists() && dir.is_dir());
        let (mut one, mut two) = (shelf.log().unwrap(), shelf.log().unwrap());
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1, "made early");
        for log in [&mut one, &mut two] {
            log.expect("run", "a").unwrap();
            log.append(0, 1, "agent", "run", "a", "private text", false, None)
                .unwrap();
        }
        let (first, second) = (dir.join("1"), dir.join("2"));
        for file in [&first, &second, &dir.join("1.keys"), &dir.join("2.keys")] {
            assert_eq!(mode(file), 0o600, "{}", file.display());
        }
        // A room that goes takes its files with it.
        drop(two);
        assert!(first.exists() && !second.exists() && !dir.join("2.keys").exists());
        // A host that is killed runs nothing: its files stay behind. The
        // next host removes them, and nothing else that was put there.
        std::mem::forget((one, shelf));
        fs::write(dir.join("notes.txt"), "not a record").unwrap();
        fs::write(dir.join("12a"), "not a record either").unwrap();
        for name in ["0", "00", "0001", "01.keys", ".keys", "1.keys.keys"] {
            fs::write(dir.join(name), "nor is this").unwrap();
        }
        fs::create_dir(dir.join("7")).unwrap();
        std::os::unix::fs::symlink(root.join("host.sock"), dir.join("8")).unwrap();
        assert!(first.exists() && dir.join("1.keys").exists());
        let mut shelf = Shelf::beside(&socket).unwrap();
        assert!(!first.exists() && !dir.join("1.keys").exists() && mode(&dir) == 0o700);
        assert_eq!(fs::read(dir.join("notes.txt")).unwrap(), b"not a record");
        assert!(dir.join("12a").exists() && dir.join("7").is_dir());
        for name in ["0", "00", "0001", "01.keys", ".keys", "1.keys.keys"] {
            assert!(dir.join(name).exists(), "{name}");
        }
        assert!(dir.join("8").symlink_metadata().is_ok());
        let mut log = shelf.log().unwrap();
        log.append(0, 1, "agent", "run", "a", "the next host", false, None)
            .unwrap();
        assert_eq!(fs::read(&first).unwrap().len(), 4 + 1 + 18 + 13 + 4);
        // A host that stops removes what it wrote. The directory stays
        // only because something else is in it.
        drop(log);
        drop(shelf);
        assert!(!first.exists() && !dir.join(MARKER).exists());
        assert_eq!(fs::read(dir.join("notes.txt")).unwrap(), b"not a record");
        // Without its marker it is no longer a shelf, and is refused.
        assert!(Shelf::beside(&socket).is_err());
        fs::remove_dir_all(root).unwrap();
    }

    /// A directory that Roost did not make is never changed, under the
    /// name a shelf has now or the name it had once. Neither is a link
    /// followed, nor a directory used that others can enter.
    #[test]
    fn a_path_that_roost_did_not_make_is_refused_and_left_as_it_was() {
        let root = root("foreign");
        let socket = root.join("host.sock");
        let (old, new) = (root.join("host.earlier"), root.join("host.sock.earlier"));
        for dir in [&old, &new] {
            fs::create_dir(dir).unwrap();
            fs::write(dir.join("notes.txt"), "a user's notes").unwrap();
            // Names a record file would have are no proof either.
            fs::write(dir.join("1"), "a user's file").unwrap();
            fs::write(dir.join("1.keys"), "another").unwrap();
        }
        let untouched = || {
            for dir in [&old, &new] {
                assert_eq!(fs::read(dir.join("notes.txt")).unwrap(), b"a user's notes");
                assert_eq!(fs::read(dir.join("1")).unwrap(), b"a user's file");
                assert_eq!(fs::read(dir.join("1.keys")).unwrap(), b"another");
                assert_eq!(fs::read_dir(dir).unwrap().count(), 3);
            }
        };
        // A host starts and stops.
        let error = Shelf::beside(&socket).err().unwrap();
        assert!(
            error.contains("host.sock.earlier is not a directory Roost made"),
            "{error}"
        );
        untouched();
        // The marker's name alone proves nothing, and neither does the
        // right mode without it.
        fs::write(new.join(MARKER), "something else").unwrap();
        fs::set_permissions(&new, fs::Permissions::from_mode(0o700)).unwrap();
        assert!(Shelf::beside(&socket).is_err());
        fs::remove_file(new.join(MARKER)).unwrap();
        untouched();
        // A shelf whose directory others can enter is not used.
        fs::write(new.join(MARKER), SIGN).unwrap();
        fs::set_permissions(&new, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(Shelf::beside(&socket).is_err());
        assert!(new.join("1").exists());
        // A marker that is a link to the real text is no marker.
        fs::set_permissions(&new, fs::Permissions::from_mode(0o700)).unwrap();
        fs::remove_file(new.join(MARKER)).unwrap();
        fs::write(root.join("sign"), SIGN).unwrap();
        std::os::unix::fs::symlink(root.join("sign"), new.join(MARKER)).unwrap();
        assert!(Shelf::beside(&socket).is_err());
        fs::remove_file(new.join(MARKER)).unwrap();
        untouched();
        // A link in place of the directory is refused, even to a shelf,
        // and what it points at is left alone.
        fs::remove_dir_all(&new).unwrap();
        let real = Shelf::beside(&root.join("real.sock")).unwrap();
        let target = root.join("real.sock.earlier");
        fs::write(target.join("5"), "a stale record").unwrap();
        std::os::unix::fs::symlink(&target, &new).unwrap();
        assert!(Shelf::beside(&socket).is_err());
        assert!(target.join("5").exists() && target.join(MARKER).exists());
        assert!(new.symlink_metadata().unwrap().file_type().is_symlink());
        drop(real);
        assert!(!target.exists());
        // A plain file under the name is refused and kept.
        fs::remove_file(&new).unwrap();
        fs::write(&new, "not a directory").unwrap();
        assert!(Shelf::beside(&socket).is_err());
        assert_eq!(fs::read(&new).unwrap(), b"not a directory");
        fs::remove_dir_all(root).unwrap();
    }

    /// A room removes its files by name when it goes. If the shelf has
    /// been moved meanwhile and something else is under that name, the
    /// files there are not the room's, and they stay.
    #[test]
    fn a_room_removes_only_the_files_it_opened() {
        let root = root("moved");
        let socket = root.join("host.sock");
        let dir = root.join("host.sock.earlier");
        let mut shelf = Shelf::beside(&socket).unwrap();
        let mut log = shelf.log().unwrap();
        log.expect("run", "a").unwrap();
        log.append(0, 1, "agent", "run", "a", "private text", false, None)
            .unwrap();
        let moved = root.join("moved-away");
        fs::rename(&dir, &moved).unwrap();
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("1"), "a user's file").unwrap();
        fs::write(dir.join("1.keys"), "another").unwrap();
        drop(log);
        drop(shelf);
        assert_eq!(fs::read(dir.join("1")).unwrap(), b"a user's file");
        assert_eq!(fs::read(dir.join("1.keys")).unwrap(), b"another");
        // The same with a link to the room's own files under the name.
        fs::remove_dir_all(&dir).unwrap();
        fs::rename(&moved, &dir).unwrap();
        let mut shelf = Shelf::beside(&socket).unwrap();
        let mut log = shelf.log().unwrap();
        log.append(0, 1, "agent", "run", "a", "private text", false, None)
            .unwrap();
        fs::rename(dir.join("1"), root.join("kept")).unwrap();
        std::os::unix::fs::symlink(root.join("kept"), dir.join("1")).unwrap();
        drop(log);
        assert!(dir.join("1").symlink_metadata().is_ok() && root.join("kept").exists());
        // A room never writes over a file that is already there.
        let mut log = shelf.log().unwrap();
        fs::write(dir.join("2"), "put there since").unwrap();
        assert!(
            log.append(0, 1, "agent", "run", "a", "text", false, None)
                .is_err()
        );
        fs::write(dir.join("2.keys"), "and this").unwrap();
        assert!(log.expect("run", "a").is_err());
        drop(log);
        assert_eq!(fs::read(dir.join("2")).unwrap(), b"put there since");
        assert_eq!(fs::read(dir.join("2.keys")).unwrap(), b"and this");
        drop(shelf);
        fs::remove_dir_all(root).unwrap();
    }
}
