//! Safe output handling.
//!
//! Rules (see TECHNICAL_DECISIONS ADR-006):
//! * Originals are never overwritten — every write uses "create new, fail if exists".
//! * Results go next to the source file; name collisions get " (2)", " (3)", …
//! * Data is written to a temporary file in the destination folder first and only
//!   renamed into place when complete, so a crash never leaves a half-written result.

use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

use crate::error::{friendly_io, Error, Result};

const MAX_ATTEMPTS: u32 = 9_999;

/// Describes the name of an output file: `<stem><suffix>.<ext>` in `dir`.
#[derive(Debug, Clone)]
pub struct OutputName {
    pub dir: PathBuf,
    pub stem: String,
    /// Inserted between the stem and the counter, e.g. " (compressed)" or " (page 3)".
    pub suffix: String,
    pub ext: String,
}

impl OutputName {
    /// Output next to `source`, keeping its stem.
    pub fn beside(source: &Path, suffix: impl Into<String>, ext: &str) -> Self {
        let dir = source
            .parent()
            .map(Path::to_path_buf)
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| PathBuf::from("."));
        let stem = source
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "output".into());
        Self {
            dir,
            stem,
            suffix: suffix.into(),
            ext: ext.to_string(),
        }
    }

    /// Candidate paths in order of preference.
    fn candidates(&self) -> impl Iterator<Item = PathBuf> + '_ {
        (1..=MAX_ATTEMPTS).map(move |n| {
            let counter = if n == 1 {
                String::new()
            } else {
                format!(" ({n})")
            };
            self.dir.join(format!(
                "{}{}{}.{}",
                self.stem, self.suffix, counter, self.ext
            ))
        })
    }
}

/// Write a new file safely. `write` receives a buffered writer to a temporary file.
/// Returns the final path. Never replaces an existing file.
pub fn write_new<F>(name: &OutputName, write: F) -> Result<PathBuf>
where
    F: FnOnce(&mut dyn Write) -> Result<()>,
{
    let mut tmp = tempfile::Builder::new()
        .prefix(".filewheel-")
        .suffix(".tmp")
        .tempfile_in(&name.dir)
        .map_err(|e| {
            Error::Write(format!(
                "can't write to {} — {}",
                name.dir.display(),
                friendly_io(&e)
            ))
        })?;

    {
        let mut buffered = BufWriter::new(tmp.as_file_mut());
        write(&mut buffered)?;
        buffered.flush()?;
    }
    tmp.as_file().sync_all()?;

    let mut tmp = tmp;
    for candidate in name.candidates() {
        match tmp.persist_noclobber(&candidate) {
            Ok(_) => return Ok(candidate),
            Err(err) if err.error.kind() == std::io::ErrorKind::AlreadyExists => {
                tmp = err.file; // name taken: try the next one
            }
            Err(err) => return Err(Error::Write(friendly_io(&err.error))),
        }
    }
    Err(Error::Write(
        "too many files with the same name in this folder".into(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_overwrites_and_numbers_collisions() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("photo.png");
        std::fs::write(&source, b"original").unwrap();
        // Pretend a previous conversion already exists.
        std::fs::write(dir.path().join("photo.jpg"), b"existing").unwrap();

        let name = OutputName::beside(&source, "", "jpg");
        let a = write_new(&name, |w| Ok(w.write_all(b"one")?)).unwrap();
        let b = write_new(&name, |w| Ok(w.write_all(b"two")?)).unwrap();

        assert_eq!(a.file_name().unwrap(), "photo (2).jpg");
        assert_eq!(b.file_name().unwrap(), "photo (3).jpg");
        assert_eq!(
            std::fs::read(dir.path().join("photo.jpg")).unwrap(),
            b"existing"
        );
        assert_eq!(std::fs::read(&source).unwrap(), b"original");
    }

    #[test]
    fn same_extension_never_replaces_source() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("photo.jpg");
        std::fs::write(&source, b"original").unwrap();
        let out = write_new(&OutputName::beside(&source, "", "jpg"), |w| {
            Ok(w.write_all(b"new")?)
        })
        .unwrap();
        assert_eq!(out.file_name().unwrap(), "photo (2).jpg");
        assert_eq!(std::fs::read(&source).unwrap(), b"original");
    }

    #[test]
    fn failed_write_leaves_no_files() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("doc.pdf");
        let res = write_new(&OutputName::beside(&source, "", "pdf"), |_| {
            Err(Error::Unsupported("boom".into()))
        });
        assert!(res.is_err());
        assert_eq!(
            std::fs::read_dir(dir.path()).unwrap().count(),
            0,
            "temp file must be cleaned up"
        );
    }
}
