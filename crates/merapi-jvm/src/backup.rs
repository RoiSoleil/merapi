use std::collections::BTreeMap;
use std::fs::{FileTimes, OpenOptions, Permissions};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, Once, PoisonError};
use std::time::SystemTime;

struct Original {
    bytes: Vec<u8>,
    modified: Option<SystemTime>,
    permissions: Permissions,
}

#[derive(Default)]
struct Kept {
    files: BTreeMap<PathBuf, Option<Original>>,
    missing: Vec<PathBuf>,
}

struct Active {
    last: u64,
    kept: BTreeMap<u64, Kept>,
}

static ACTIVE: Mutex<Active> = Mutex::new(Active {
    last: 0,
    kept: BTreeMap::new(),
});

fn active() -> MutexGuard<'static, Active> {
    ACTIVE.lock().unwrap_or_else(PoisonError::into_inner)
}

fn read(path: &Path) -> std::io::Result<Option<Original>> {
    let metadata = match std::fs::metadata(path) {
        Ok(metadata) => metadata,
        Err(e) if e.kind() == ErrorKind::NotFound && path.symlink_metadata().is_err() => {
            return Ok(None);
        }
        Err(e) => return Err(e),
    };
    if !metadata.is_file() {
        return Err(ErrorKind::InvalidInput.into());
    }
    Ok(Some(Original {
        bytes: std::fs::read(path)?,
        modified: metadata.modified().ok(),
        permissions: metadata.permissions(),
    }))
}

fn resolved(path: &Path) -> PathBuf {
    for ancestor in path.ancestors() {
        if let Ok(real) = ancestor.canonicalize() {
            return match path.strip_prefix(ancestor) {
                Ok(rest) if !rest.as_os_str().is_empty() => real.join(rest),
                _ => real,
            };
        }
    }
    path.to_path_buf()
}

impl Kept {
    fn keep(&mut self, path: &Path) -> std::io::Result<()> {
        let path = resolved(path);
        if self.files.contains_key(&path) {
            return Ok(());
        }
        let original = read(&path)?;
        if original.is_none() {
            for parent in path.ancestors().skip(1) {
                if parent.symlink_metadata().is_ok() || self.missing.iter().any(|m| m == parent) {
                    break;
                }
                self.missing.push(parent.to_path_buf());
            }
        }
        self.files.insert(path, original);
        Ok(())
    }

    fn restore(self) {
        for (path, original) in self.files {
            let Some(original) = original else {
                let _ = std::fs::remove_file(path);
                continue;
            };
            let current = read(&path).ok().flatten();
            let written = current.as_ref().is_none_or(|c| c.bytes != original.bytes);
            if written {
                if let Some(parent) = path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                if let Err(e) = std::fs::write(&path, &original.bytes) {
                    eprintln!("warning: Merapi cannot restore {}: {e}", path.display());
                    continue;
                }
                if current.is_none() {
                    let _ = std::fs::set_permissions(&path, original.permissions);
                }
            }
            if let Some(modified) = original.modified
                && (written || current.and_then(|c| c.modified) != Some(modified))
                && let Ok(file) = OpenOptions::new().write(true).open(&path)
            {
                let _ = file.set_times(FileTimes::new().set_modified(modified));
            }
        }
        let mut missing = self.missing;
        missing.sort_by_key(|path| std::cmp::Reverse(path.components().count()));
        for directory in missing {
            let _ = std::fs::remove_dir(directory);
        }
    }
}

pub(crate) fn keep(id: u64, path: &Path) -> bool {
    active()
        .kept
        .get_mut(&id)
        .is_some_and(|kept| kept.keep(path).is_ok())
}

pub(crate) fn restore(id: u64) {
    let kept = active().kept.get_mut(&id).map(std::mem::take);
    if let Some(kept) = kept {
        kept.restore();
    }
}

fn restore_before_abort() {
    static HOOK: Once = Once::new();
    HOOK.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let kept = match ACTIVE.try_lock() {
                Ok(mut active) => std::mem::take(&mut active.kept),
                Err(_) => BTreeMap::new(),
            };
            for kept in kept.into_values() {
                kept.restore();
            }
            previous(info);
        }));
    });
}

pub struct Backup(u64);

impl Backup {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Backup {
        if cfg!(panic = "abort") {
            restore_before_abort();
        }
        let mut active = active();
        active.last += 1;
        let id = active.last;
        active.kept.insert(id, Kept::default());
        Backup(id)
    }

    pub fn id(&self) -> u64 {
        self.0
    }

    pub fn holds(&self) -> bool {
        active()
            .kept
            .get(&self.0)
            .is_some_and(|kept| !kept.files.is_empty())
    }

    pub fn restore(&self) {
        restore(self.0);
    }

    pub fn settle(&self) {
        if let Some(kept) = active().kept.get_mut(&self.0) {
            *kept = Kept::default();
        }
    }
}

impl Drop for Backup {
    fn drop(&mut self) {
        self.restore();
        active().kept.remove(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn old(path: &Path) -> SystemTime {
        let time = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000);
        let file = OpenOptions::new().write(true).open(path).unwrap();
        file.set_times(FileTimes::new().set_modified(time)).unwrap();
        time
    }

    fn state(path: &Path) -> (Vec<u8>, SystemTime) {
        let metadata = std::fs::metadata(path).unwrap();
        (std::fs::read(path).unwrap(), metadata.modified().unwrap())
    }

    #[test]
    fn originals_come_back_unless_settled() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("empty")).unwrap();
        let names = ["changed", "same", "read", "deleted"];
        for name in names {
            std::fs::write(root.join(name), name).unwrap();
        }
        let time = names.map(|name| old(&root.join(name)))[0];
        let change = |backup: &Backup| {
            for path in [
                "changed",
                "same",
                "read",
                "deleted",
                "empty/x",
                "new/deep/x",
            ] {
                assert!(keep(backup.id(), &root.join(path)));
            }
            assert!(!keep(backup.id(), &root.join("empty")));
            std::fs::write(root.join("changed"), "other").unwrap();
            assert!(keep(backup.id(), &root.join("changed")));
            std::fs::write(root.join("same"), "same").unwrap();
            std::fs::remove_file(root.join("deleted")).unwrap();
            std::fs::write(root.join("empty/x"), "x").unwrap();
            std::fs::create_dir_all(root.join("new/deep")).unwrap();
            std::fs::write(root.join("new/deep/x"), "x").unwrap();
        };
        let check = || {
            for name in names {
                assert_eq!(state(&root.join(name)), (name.into(), time), "{name}");
            }
            assert!(root.join("empty").is_dir() && !root.join("empty/x").exists());
            assert!(!root.join("new").exists());
        };
        let backup = Backup::new();
        change(&backup);
        assert!(backup.holds());
        backup.restore();
        assert!(!backup.holds());
        check();
        change(&backup);
        drop(backup);
        check();
        let panicked = std::panic::catch_unwind(|| {
            let backup = Backup::new();
            change(&backup);
            panic!("between the trial and the check");
        });
        assert!(panicked.is_err());
        check();
        let (backup, other) = (Backup::new(), Backup::new());
        change(&backup);
        drop(other);
        backup.settle();
        drop(backup);
        assert_eq!(std::fs::read(root.join("changed")).unwrap(), b"other");
        assert!(root.join("new/deep/x").exists() && !root.join("deleted").exists());
    }
}
