use std::fs::{self, File, Metadata};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;

use super::Ini;
use crate::ensure_outside_repo;

#[derive(Clone, Copy, PartialEq, Eq)]
struct FileVersion {
    modified: SystemTime,
    len: u64,
}

impl FileVersion {
    fn from_metadata(metadata: Metadata) -> io::Result<Self> {
        Ok(Self {
            modified: metadata.modified()?,
            len: metadata.len(),
        })
    }
}

/// A settings document and the version that was read or last written.
#[derive(Clone)]
pub struct SettingsFile {
    path: PathBuf,
    document: Ini,
    version: Option<FileVersion>,
}

impl SettingsFile {
    pub fn read(path: PathBuf) -> io::Result<Self> {
        ensure_outside_repo(&path).map_err(io::Error::other)?;
        match File::open(&path) {
            Ok(mut file) => {
                let version = FileVersion::from_metadata(file.metadata()?)?;
                let mut text = String::new();
                file.read_to_string(&mut text)?;
                Ok(Self {
                    path,
                    document: Ini::parse(&text),
                    version: Some(version),
                })
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Self {
                path,
                document: Ini::default(),
                version: None,
            }),
            Err(error) => Err(error),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn document(&self) -> &Ini {
        &self.document
    }

    pub fn exists(&self) -> bool {
        self.version.is_some()
    }

    /// Reuse the cached document unless another editor changed it on disk.
    /// This check runs only when persisting a change, never during play.
    pub fn update(&mut self, edit: impl FnOnce(&mut Ini, bool)) -> io::Result<()> {
        let current = match fs::metadata(&self.path) {
            Ok(metadata) => Some(FileVersion::from_metadata(metadata)?),
            Err(error) if error.kind() == io::ErrorKind::NotFound && !self.exists() => None,
            Err(error) => return Err(error),
        };
        let mut document = if current == self.version {
            self.document.clone()
        } else {
            Self::read(self.path.clone())?.document
        };
        edit(&mut document, current.is_some());
        self.replace(document)
    }

    pub fn replace(&mut self, document: Ini) -> io::Result<()> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        ensure_outside_repo(&self.path).map_err(io::Error::other)?;
        let new = self.path.with_extension(format!(
            "ini.{}.{}.new",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let mut file = File::create_new(&new)?;
        let written = file.write_all(document.text().as_bytes());
        drop(file);
        let result = written.and_then(|()| {
            let version = FileVersion::from_metadata(fs::metadata(&new)?)?;
            fs::rename(&new, &self.path)?;
            self.document = document;
            self.version = Some(version);
            Ok(())
        });
        if result.is_err() {
            let _ = fs::remove_file(new);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_keep_cached_values_until_a_write_merges_external_changes() {
        let path = std::env::temp_dir().join(format!("larp-ini-cache-{}.ini", std::process::id()));
        fs::write(&path, "[launch]\nconsole = series-s\n").unwrap();
        let mut file = SettingsFile::read(path.clone()).unwrap();

        fs::write(&path, "[launch]\nconsole = series-x\n; another editor\n").unwrap();
        assert_eq!(
            file.document().entries().next().unwrap().value(),
            "series-s"
        );

        file.update(|document, _| document.set("startup", "no_mods", "on"))
            .unwrap();
        assert_eq!(
            file.document().entries().next().unwrap().value(),
            "series-x"
        );
        assert!(file.document().text().contains("; another editor"));

        file.update(|document, _| document.set("launch", "show_intro", "off"))
            .unwrap();
        let saved = fs::read_to_string(&path).unwrap();
        fs::remove_file(path).unwrap();
        assert_eq!(saved, file.document().text());
    }
}
