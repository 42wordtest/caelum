use std::{
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

mod store;

static NEXT: AtomicU64 = AtomicU64::new(0);

pub(super) struct TempDirectory(PathBuf);

impl TempDirectory {
    pub fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "caelum-automation-test-{label}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&path).expect("create automation test directory");
        Self(path)
    }

    pub fn path(&self) -> &std::path::Path {
        &self.0
    }

    pub fn database(&self) -> PathBuf {
        self.0.join("automations.sqlite3")
    }
}

impl Drop for TempDirectory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
