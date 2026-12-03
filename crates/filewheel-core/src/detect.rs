//! File type detection by content (magic bytes). Extensions are never trusted on their own.

use std::path::Path;

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum FileKind {
    Jpeg,
    Png,
    Webp,
    Tiff,
    Bmp,
    Gif,
    Heic,
    Pdf,
    Directory,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Category {
    Image,
    Pdf,
    Unsupported,
}

impl FileKind {
    pub fn category(self) -> Category {
        use FileKind::*;
        match self {
            Jpeg | Png | Webp | Tiff | Bmp | Gif => Category::Image,
            Pdf => Category::Pdf,
            Heic | Directory | Unknown => Category::Unsupported,
        }
    }

    pub fn label(self) -> &'static str {
        use FileKind::*;
        match self {
            Jpeg => "JPG",
            Png => "PNG",
            Webp => "WEBP",
            Tiff => "TIFF",
            Bmp => "BMP",
            Gif => "GIF",
            Heic => "HEIC",
            Pdf => "PDF",
            Directory => "Folder",
            Unknown => "Unknown",
        }
    }

    /// Why this kind cannot be processed yet (for user-facing messages).
    pub fn unsupported_reason(self) -> Option<&'static str> {
        match self {
            FileKind::Heic => {
                Some("HEIC photos are not supported yet (planned via Windows' own decoder).")
            }
            FileKind::Directory => {
                Some("Folders are not supported yet — drop the files inside instead.")
            }
            FileKind::Unknown => Some("This file type is not supported yet."),
            _ => None,
        }
    }
}

/// Detect a file's type from its content.
pub fn detect(path: &Path) -> FileKind {
    if path.is_dir() {
        return FileKind::Directory;
    }
    match infer::get_from_path(path) {
        Ok(Some(kind)) => match kind.mime_type() {
            "image/jpeg" => FileKind::Jpeg,
            "image/png" => FileKind::Png,
            "image/webp" => FileKind::Webp,
            "image/tiff" => FileKind::Tiff,
            "image/bmp" => FileKind::Bmp,
            "image/gif" => FileKind::Gif,
            "image/heif" | "image/heic" | "image/heif-sequence" | "image/heic-sequence" => {
                FileKind::Heic
            }
            "application/pdf" => FileKind::Pdf,
            _ => FileKind::Unknown,
        },
        _ => FileKind::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn detects_by_content_not_extension() {
        let dir = tempfile::tempdir().unwrap();
        // A PNG saved with a .jpg extension must still be detected as PNG.
        let path = dir.path().join("lying.jpg");
        image::RgbImage::new(4, 4)
            .save_with_format(&path, image::ImageFormat::Png)
            .unwrap();
        assert_eq!(detect(&path), FileKind::Png);
    }

    #[test]
    fn text_is_unknown() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("note.pdf");
        std::fs::File::create(&path)
            .unwrap()
            .write_all(b"hello")
            .unwrap();
        assert_eq!(detect(&path), FileKind::Unknown);
    }

    #[test]
    fn folders_are_detected() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(detect(dir.path()), FileKind::Directory);
    }
}
