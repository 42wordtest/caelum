//! Recovery files are independent copies, never links to the mutable workspace.
//! Only the serial workspace writer (or an explicit restore under its lock) writes here.
use super::{Snapshot, Store};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

mod preview;
pub use preview::RecoveryPreview;

#[cfg(test)]
mod tests;

const HISTORY: usize = 5;
const INTERVAL: u64 = 15 * 60;
const MIGRATION: &str = "before-migration.json";
const LATEST: &str = "latest.json";
const SETTINGS: &str = "settings.json";

#[derive(Clone)]
pub struct RecoveryCopy {
    path: PathBuf,
    pub date: SystemTime,
    pub before_migration: bool,
}

impl RecoveryCopy {
    pub fn preview(&self) -> Result<RecoveryPreview, String> {
        RecoveryPreview::read(&self.path)
    }
}

fn parent(path: &Path) -> &Path {
    path.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

// A fresh 0600 inode on the same filesystem. A stale temporary file from a
// killed process cannot be followed, mistaken for a snapshot, or reused.
fn replace(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let dir = parent(path);
    let mut temp = tempfile::NamedTempFile::new_in(dir)?;
    temp.write_all(bytes)?;
    temp.as_file().sync_all()?;
    temp.persist(path)?;
    fs::File::open(dir)?.sync_all()
}

impl Snapshot {
    fn has_work(&self) -> bool {
        !self.sessions.is_empty()
            || !self.projects.is_empty()
            || !self.home.text.is_empty()
            || !self.home.attachments.is_empty()
            || !self.remote.checkouts.is_empty()
    }

    fn recoverable(&self) -> bool {
        self.has_work()
            || self.preferences != Default::default()
            || !self.remote.ssh_machines.is_empty()
    }

    fn validated_bytes(&self) -> Result<Vec<u8>, String> {
        if self.version != 1 {
            return Err("Unsupported workspace version".into());
        }
        let bytes = serde_json::to_vec(self).map_err(|e| e.to_string())?;
        // In particular, non-finite floats serialize to null, which is not
        // necessarily readable as the original field type.
        serde_json::from_slice::<Self>(&bytes).map_err(|e| e.to_string())?;
        Ok(bytes)
    }
}

impl Store {
    fn recovery_dir(&self) -> PathBuf {
        let mut path = self.0.as_os_str().to_owned();
        path.push(".recovery");
        path.into()
    }

    fn private_dir(&self) -> io::Result<PathBuf> {
        let dir = self.recovery_dir();
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        if !dir.try_exists()? {
            builder.recursive(true).create(&dir)?;
            fs::File::open(parent(&dir))?.sync_all()?;
        }
        if !dir.symlink_metadata()?.is_dir() {
            return Err(io::Error::other("Invalid workspace recovery directory"));
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if dir.metadata()?.permissions().mode() & 0o077 != 0 {
                fs::set_permissions(&dir, fs::Permissions::from_mode(0o700))?;
            }
        }
        Ok(dir)
    }

    pub(super) fn before_migration(&self, state: &Snapshot, bytes: &[u8]) -> Result<(), String> {
        if state.recoverable() {
            self.private_dir()
                .and_then(|dir| replace(&dir.join(MIGRATION), bytes))
                .map_err(|e| format!("Cannot preserve the workspace before migration: {e}"))?;
        }
        Ok(())
    }

    pub(super) fn check_missing_workspace(&self) -> Result<(), String> {
        if self.copies().map_err(|e| e.to_string())?.is_empty() {
            Ok(())
        } else {
            Err("The workspace file is missing. Saved copies are available.".into())
        }
    }

    fn copies(&self) -> io::Result<Vec<RecoveryCopy>> {
        let entries = match fs::read_dir(self.recovery_dir()) {
            Ok(entries) => entries,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e),
        };
        let mut copies = Vec::new();
        for entry in entries {
            let entry = entry?;
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if !matches!(&*name, LATEST | MIGRATION | SETTINGS)
                && !name
                    .strip_prefix("snapshot-")
                    .and_then(|s| s.strip_suffix(".json"))
                    .is_some_and(|s| s.parse::<u64>().is_ok())
            {
                continue;
            }
            if entry.file_type()?.is_file() {
                copies.push(RecoveryCopy {
                    date: entry.metadata()?.modified()?,
                    path: entry.path(),
                    before_migration: name == MIGRATION,
                });
            }
        }
        copies.sort_by_key(|c| std::cmp::Reverse(c.date));
        Ok(copies)
    }

    pub fn recovery_copies(&self) -> Result<Vec<RecoveryCopy>, String> {
        let mut copies = self.copies().map_err(|e| e.to_string())?;
        // Never offer a partial or externally damaged copy as a restore point.
        let mut seen = std::collections::HashSet::new();
        copies.retain(|copy| {
            use sha2::{Digest, Sha256};
            let Ok(bytes) = fs::read(&copy.path) else {
                return false;
            };
            Self::decode(&bytes).is_ok_and(|s| s.recoverable())
                && (copy.before_migration || seen.insert(Sha256::digest(bytes)))
        });
        Ok(copies)
    }

    fn retain(&self, bytes: &[u8], bucket: u64) -> io::Result<()> {
        let dir = self.private_dir()?;
        // Typing may save many times a second. Keep the first good copy per
        // interval independently of the most recent edit.
        let first = dir.join(format!("snapshot-{bucket}.json"));
        if !first.try_exists()? {
            replace(&first, bytes)?;
            for old in self
                .copies()?
                .into_iter()
                .filter(|c| {
                    !c.before_migration && !c.path.ends_with(LATEST) && !c.path.ends_with(SETTINGS)
                })
                .skip(HISTORY)
            {
                fs::remove_file(old.path)?;
            }
        }
        replace(&dir.join(LATEST), bytes)
    }

    pub(super) fn seed_backup(&self, state: &Snapshot, bytes: &[u8]) -> Result<(), String> {
        let slot = if state.has_work() { LATEST } else { SETTINGS };
        if !self
            .recovery_dir()
            .join(slot)
            .try_exists()
            .map_err(|e| e.to_string())?
        {
            self.backup(state, bytes)?;
        }
        Ok(())
    }

    fn backup(&self, state: &Snapshot, bytes: &[u8]) -> Result<(), String> {
        if state.has_work() {
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default();
            self.retain(bytes, now.as_secs() / INTERVAL)
                .map_err(|e| e.to_string())?;
        } else if state.recoverable() {
            // Settings alone must never evict drafts or session links.
            self.private_dir()
                .and_then(|dir| replace(&dir.join(SETTINGS), bytes))
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub(super) fn write(&self, state: &Snapshot) -> Result<(), String> {
        let bytes = state.validated_bytes()?;
        fs::create_dir_all(parent(&self.0)).map_err(|e| e.to_string())?;
        self.backup(state, &bytes)?;
        replace(&self.0, &bytes).map_err(|e| e.to_string())
    }

    /// The caller holds the workspace lock and has drained the serial writer.
    /// The original is durable before the single commit point (primary rename).
    pub fn restore(&self, preview: &RecoveryPreview) -> Result<Option<PathBuf>, String> {
        let bytes = preview.state.validated_bytes()?;
        let dir = self.private_dir().map_err(|e| e.to_string())?;
        let original = match fs::read(&self.0) {
            Ok(old) => {
                let path = dir.join(format!("original-{}.json", uuid::Uuid::new_v4()));
                replace(&path, &old).map_err(|e| format!("Cannot preserve original: {e}"))?;
                Some(path)
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(e.to_string()),
        };
        replace(&self.0, &bytes).map_err(|e| format!("Cannot restore workspace: {e}"))?;
        Ok(original)
    }
}
