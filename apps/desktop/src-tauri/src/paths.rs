//! Data directory layout: `%APPDATA%\HahnMatek\` (SPEC §5.1, ADR-001).

use std::path::{Path, PathBuf};

use tauri::{AppHandle, Manager, Runtime};

pub struct DataDirs {
    root: PathBuf,
}

impl DataDirs {
    /// `data_dir()` is `%APPDATA%` (Roaming) on Windows. We deliberately do not use `app_data_dir()`,
    /// which would name the folder after the bundle identifier.
    pub fn resolve<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<Self> {
        Ok(Self {
            root: app.path().data_dir()?.join("HahnMatek"),
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn database(&self) -> PathBuf {
        self.root.join("matek.db")
    }

    pub fn assets(&self) -> PathBuf {
        self.root.join("assets")
    }

    pub fn ensure(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(self.root())?;
        std::fs::create_dir_all(self.assets().join("inbox"))
    }
}
