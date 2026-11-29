//! A second copy of the identity key, outside the game folder.
//!
//! `identity.key` sits beside the game's settings, so reinstalling the game or wiping
//! its folder used to end the identity for good. Every key this PC uses is also kept
//! in the user's own data folder (`%APPDATA%\SJK\key-backup` on Windows), one file per
//! key named after its key id, never overwritten and never removed. When
//! `identity.key` is missing, the key used last is put back instead of a new one being
//! made. A new PC or a reinstalled system still loses it: passkeys on the player's SJK
//! page cover that.

use crate::keys::{Identity, KeyError};
use std::path::{Path, PathBuf};

/// The file in the backup folder that names the key used last.
const CURRENT: &str = "current";
/// The extension of a key's copy in the backup folder.
const EXTENSION: &str = "key";

/// How [`load_or_create`] got the key.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Origin {
    /// `identity.key` was there.
    Existing,
    /// There was no key anywhere: a new one was made.
    Created,
    /// `identity.key` was missing and was put back from this copy.
    Restored(PathBuf),
}

/// The key, how it was found, and why the backup could not be written (the key
/// works anyway; the caller logs it).
#[derive(Debug)]
pub struct Loaded {
    /// The player's key.
    pub identity: Identity,
    /// Where it came from.
    pub origin: Origin,
    /// Why the copy could not be kept, if it could not.
    pub backup_error: Option<String>,
}

/// The backup folder for this user: `%APPDATA%\SJK\key-backup` on Windows,
/// `~/Library/Application Support/SJK/key-backup` on macOS, else
/// `$XDG_DATA_HOME/SJK/key-backup` (`~/.local/share`). `None` when the system names
/// no such folder.
pub fn default_folder() -> Option<PathBuf> {
    let var = |name: &str| {
        std::env::var_os(name)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    };
    let base = if cfg!(windows) {
        var("APPDATA")?
    } else if cfg!(target_os = "macos") {
        var("HOME")?.join("Library").join("Application Support")
    } else {
        var("XDG_DATA_HOME").or_else(|| Some(var("HOME")?.join(".local").join("share")))?
    };
    Some(base.join("SJK").join("key-backup"))
}

/// The key at `path` as [`Identity::load_or_create`] gives it, except that a missing
/// file is first restored from `backup` (the key used last there), and that the key
/// is then copied into `backup`. A damaged `identity.key` is still reported and left
/// alone: the backup never replaces a file that exists.
pub fn load_or_create(path: &Path, backup: Option<&Path>) -> Result<Loaded, KeyError> {
    // A backup folder that is the key's own folder protects nothing.
    let backup = backup.filter(|folder| path.parent() != Some(*folder));
    let mut origin = Origin::Existing;
    if !path.exists() {
        origin = Origin::Created;
        if let Some((copy, identity)) = backup.and_then(latest) {
            match identity.create_file(path) {
                Ok(()) => origin = Origin::Restored(copy),
                // Another instance made it meanwhile: use theirs.
                Err(KeyError::Io(error)) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
    }
    let identity = Identity::load_or_create(path)?;
    let backup_error = backup
        .and_then(|folder| keep(folder, &identity).err())
        .map(|error| format!("key backup: {error}"));
    Ok(Loaded {
        identity,
        origin,
        backup_error,
    })
}

/// Copy `identity` into `folder` unless it is there, and mark it as the key used last.
fn keep(folder: &Path, identity: &Identity) -> Result<(), KeyError> {
    let copy = folder.join(format!("{}.{EXTENSION}", identity.key_id()));
    match identity.create_file(&copy) {
        Ok(()) => {}
        Err(KeyError::Io(error)) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(error) => return Err(error),
    }
    let current = folder.join(CURRENT);
    if std::fs::read_to_string(&current)
        .ok()
        .as_deref()
        .map(str::trim)
        != Some(&identity.key_id())
    {
        std::fs::write(current, format!("{}\n", identity.key_id()))?;
    }
    Ok(())
}

/// The key used last in `folder`: the one `current` names, else the newest copy that
/// reads as a key.
fn latest(folder: &Path) -> Option<(PathBuf, Identity)> {
    let read = |path: PathBuf| {
        let identity = Identity::parse(&std::fs::read_to_string(&path).ok()?).ok()?;
        Some((path, identity))
    };
    let named = std::fs::read_to_string(folder.join(CURRENT))
        .ok()
        .map(|id| id.trim().to_owned())
        .filter(|id| !id.is_empty() && id.chars().all(|c| c.is_ascii_hexdigit()))
        .and_then(|id| read(folder.join(format!("{id}.{EXTENSION}"))));
    if named.is_some() {
        return named;
    }
    let mut copies: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(folder)
        .ok()?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == EXTENSION))
        .filter_map(|path| Some((std::fs::metadata(&path).ok()?.modified().ok()?, path)))
        .collect();
    copies.sort();
    copies.into_iter().rev().find_map(|(_, path)| read(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folders() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let root = tempfile::tempdir().unwrap();
        let key = root.path().join("game").join("identity.key");
        let backup = root.path().join("appdata").join("key-backup");
        (root, key, backup)
    }

    #[test]
    fn a_new_key_is_backed_up_and_put_back_when_the_game_folder_loses_it() {
        let (_root, key, backup) = folders();
        let first = load_or_create(&key, Some(&backup)).unwrap();
        assert_eq!(first.origin, Origin::Created);
        assert!(first.backup_error.is_none());
        let id = first.identity.key_id();
        assert!(backup.join(format!("{id}.key")).exists());

        std::fs::remove_dir_all(key.parent().unwrap()).unwrap();
        let again = load_or_create(&key, Some(&backup)).unwrap();
        assert!(matches!(again.origin, Origin::Restored(_)));
        assert_eq!(again.identity.key_id(), id);
        assert_eq!(Identity::load_or_create(&key).unwrap().key_id(), id);
    }

    #[test]
    fn an_existing_key_is_copied_and_the_last_one_used_comes_back() {
        let (_root, key, backup) = folders();
        let old = Identity::from_seed([1; 32]);
        let new = Identity::from_seed([2; 32]);
        std::fs::create_dir_all(key.parent().unwrap()).unwrap();
        std::fs::write(&key, old.to_file_text()).unwrap();
        assert_eq!(
            load_or_create(&key, Some(&backup)).unwrap().origin,
            Origin::Existing
        );
        std::fs::write(&key, new.to_file_text()).unwrap();
        load_or_create(&key, Some(&backup)).unwrap();
        // Both copies are kept; the last one used is restored.
        assert!(backup.join(format!("{}.key", old.key_id())).exists());
        std::fs::remove_file(&key).unwrap();
        let restored = load_or_create(&key, Some(&backup)).unwrap();
        assert_eq!(restored.identity.key_id(), new.key_id());
    }

    #[test]
    fn a_damaged_key_is_never_replaced_by_the_backup() {
        let (_root, key, backup) = folders();
        load_or_create(&key, Some(&backup)).unwrap();
        std::fs::write(&key, "garbage").unwrap();
        assert!(matches!(
            load_or_create(&key, Some(&backup)),
            Err(KeyError::Corrupt(_))
        ));
        assert_eq!(std::fs::read_to_string(&key).unwrap(), "garbage");
    }

    #[test]
    fn without_current_the_newest_readable_copy_is_used() {
        let (_root, key, backup) = folders();
        std::fs::create_dir_all(&backup).unwrap();
        let only = Identity::from_seed([5; 32]);
        std::fs::write(
            backup.join(format!("{}.key", only.key_id())),
            only.to_file_text(),
        )
        .unwrap();
        std::fs::write(backup.join("broken.key"), "garbage").unwrap();
        let loaded = load_or_create(&key, Some(&backup)).unwrap();
        assert_eq!(loaded.identity.key_id(), only.key_id());
    }

    #[test]
    fn a_backup_folder_that_is_the_key_folder_is_ignored() {
        let (_root, key, _) = folders();
        let folder = key.parent().unwrap().to_path_buf();
        let loaded = load_or_create(&key, Some(&folder)).unwrap();
        assert_eq!(loaded.origin, Origin::Created);
        assert!(!folder.join(CURRENT).exists());
    }

    #[test]
    fn no_backup_folder_behaves_as_before() {
        let (_root, key, _) = folders();
        let loaded = load_or_create(&key, None).unwrap();
        assert_eq!(loaded.origin, Origin::Created);
        assert!(loaded.backup_error.is_none());
    }
}
