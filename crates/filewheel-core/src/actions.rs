//! Central action registry. The wheel is entirely data-driven from here:
//! the UI asks [`resolve`] which actions fit the dropped files and renders whatever comes back.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::detect::{detect, Category, FileKind};
use crate::image_ops::ImageTarget;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ActionId {
    #[serde(rename = "image.to_jpg")]
    ImageToJpg,
    #[serde(rename = "image.to_png")]
    ImageToPng,
    #[serde(rename = "image.to_webp")]
    ImageToWebp,
    #[serde(rename = "image.to_tiff")]
    ImageToTiff,
    #[serde(rename = "image.to_bmp")]
    ImageToBmp,
    #[serde(rename = "image.to_gif")]
    ImageToGif,
    #[serde(rename = "image.resize_half")]
    ImageResizeHalf,
    #[serde(rename = "image.compress")]
    ImageCompress,
    #[serde(rename = "pdf.merge")]
    PdfMerge,
    #[serde(rename = "pdf.split")]
    PdfSplit,
    #[serde(rename = "pdf.rotate_cw")]
    PdfRotateClockwise,
    #[serde(rename = "pdf.rotate_ccw")]
    PdfRotateCounterClockwise,
    #[serde(rename = "pdf.to_png")]
    PdfToPng,
    #[serde(rename = "pdf.to_jpg")]
    PdfToJpg,
}

/// What the UI needs to draw one wheel segment.
#[derive(Debug, Clone, Serialize)]
pub struct ActionInfo {
    pub id: ActionId,
    /// Short label shown on the wheel ("JPG", "Merge").
    pub label: &'static str,
    /// Longer description for tooltips and the action list.
    pub description: &'static str,
    /// Icon name understood by the frontend.
    pub icon: &'static str,
}

impl ActionId {
    pub fn info(self) -> ActionInfo {
        use ActionId::*;
        let (label, description, icon) = match self {
            ImageToJpg => ("JPG", "Convert to JPG", "format"),
            ImageToPng => ("PNG", "Convert to PNG", "format"),
            ImageToWebp => ("WEBP", "Convert to WEBP (lossless)", "format"),
            ImageToTiff => ("TIFF", "Convert to TIFF", "format"),
            ImageToBmp => ("BMP", "Convert to BMP", "format"),
            ImageToGif => ("GIF", "Convert to GIF", "format"),
            ImageResizeHalf => ("50%", "Resize to half the width and height", "resize"),
            ImageCompress => (
                "Compress",
                "Make the file smaller (JPG and PNG)",
                "compress",
            ),
            PdfMerge => ("Merge", "Merge into one PDF, in the order dropped", "merge"),
            PdfSplit => ("Split", "Split into one PDF per page", "split"),
            PdfRotateClockwise => ("Rotate ↻", "Rotate all pages 90° clockwise", "rotate-cw"),
            PdfRotateCounterClockwise => (
                "Rotate ↺",
                "Rotate all pages 90° anticlockwise",
                "rotate-ccw",
            ),
            PdfToPng => ("PNG", "Save every page as a PNG image", "format"),
            PdfToJpg => ("JPG", "Save every page as a JPG image", "format"),
        };
        ActionInfo {
            id: self,
            label,
            description,
            icon,
        }
    }

    pub fn image_target(self) -> Option<ImageTarget> {
        use ActionId::*;
        Some(match self {
            ImageToJpg => ImageTarget::Jpeg,
            ImageToPng => ImageTarget::Png,
            ImageToWebp => ImageTarget::Webp,
            ImageToTiff => ImageTarget::Tiff,
            ImageToBmp => ImageTarget::Bmp,
            ImageToGif => ImageTarget::Gif,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct DroppedFile {
    pub path: PathBuf,
    pub kind: FileKind,
}

#[derive(Debug, Clone, Serialize)]
pub struct Skipped {
    pub path: PathBuf,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Resolution {
    /// Files that the offered actions will process (unsupported ones removed).
    pub files: Vec<DroppedFile>,
    /// Files that will be ignored, with the reason.
    pub skipped: Vec<Skipped>,
    /// Actions to show on the wheel, in display order (clockwise from the top).
    pub actions: Vec<ActionInfo>,
    /// Shown instead of the wheel when no action applies.
    pub message: Option<String>,
    /// Short summary for the wheel centre, e.g. "3 images".
    pub summary: String,
}

/// Decide which actions apply to a set of dropped paths.
pub fn resolve(paths: &[PathBuf]) -> Resolution {
    let mut files = Vec::new();
    let mut skipped = Vec::new();
    for path in paths {
        let kind = detect(path);
        match kind.unsupported_reason() {
            Some(reason) => skipped.push(Skipped {
                path: path.clone(),
                reason: reason.into(),
            }),
            None => files.push(DroppedFile {
                path: path.clone(),
                kind,
            }),
        }
    }

    let images = files
        .iter()
        .filter(|f| f.kind.category() == Category::Image)
        .count();
    let pdfs = files
        .iter()
        .filter(|f| f.kind.category() == Category::Pdf)
        .count();

    let mut message = None;
    let mut actions: Vec<ActionId> = Vec::new();
    let summary;

    if files.is_empty() {
        summary = "Nothing to do".into();
        message = Some(match skipped.first() {
            Some(s) if skipped.len() == 1 => s.reason.clone(),
            _ => "None of these files are supported yet.".into(),
        });
    } else if images > 0 && pdfs > 0 {
        summary = format!(
            "{images} image{} + {pdfs} PDF{}",
            plural(images),
            plural(pdfs)
        );
        message = Some(
            "Images and PDFs can't be processed together yet — drop one type at a time.".into(),
        );
    } else if images > 0 {
        summary = format!("{images} image{}", plural(images));
        let all_same = |k: FileKind| files.iter().all(|f| f.kind == k);
        use ActionId::*;
        for (action, kind) in [
            (ImageToJpg, FileKind::Jpeg),
            (ImageToPng, FileKind::Png),
            (ImageToWebp, FileKind::Webp),
            (ImageToTiff, FileKind::Tiff),
            (ImageToBmp, FileKind::Bmp),
            (ImageToGif, FileKind::Gif),
        ] {
            if !all_same(kind) {
                actions.push(action);
            }
        }
        actions.push(ImageResizeHalf);
        if files
            .iter()
            .all(|f| matches!(f.kind, FileKind::Jpeg | FileKind::Png))
        {
            actions.push(ImageCompress);
        }
    } else {
        summary = format!("{pdfs} PDF{}", plural(pdfs));
        use ActionId::*;
        if pdfs >= 2 {
            actions.push(PdfMerge);
        }
        actions.extend([
            PdfSplit,
            PdfRotateClockwise,
            PdfRotateCounterClockwise,
            PdfToPng,
            PdfToJpg,
        ]);
    }

    Resolution {
        files,
        skipped,
        actions: actions.into_iter().map(ActionId::info).collect(),
        message,
        summary,
    }
}

fn plural(n: usize) -> &'static str {
    if n == 1 {
        ""
    } else {
        "s"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(dir: &std::path::Path, name: &str) -> PathBuf {
        let p = dir.join(name);
        image::RgbImage::new(2, 2)
            .save_with_format(&p, image::ImageFormat::Png)
            .unwrap();
        p
    }

    #[test]
    fn png_does_not_offer_png() {
        let dir = tempfile::tempdir().unwrap();
        let r = resolve(&[png(dir.path(), "a.png")]);
        let ids: Vec<_> = r.actions.iter().map(|a| a.id).collect();
        assert!(!ids.contains(&ActionId::ImageToPng));
        assert!(ids.contains(&ActionId::ImageToJpg));
        assert!(ids.contains(&ActionId::ImageCompress));
        assert!(r.message.is_none());
        assert!(r.actions.len() <= 8, "wheel must not exceed 8 segments");
    }

    #[test]
    fn unsupported_files_are_skipped_with_reason() {
        let dir = tempfile::tempdir().unwrap();
        let txt = dir.path().join("x.txt");
        std::fs::write(&txt, "plain text").unwrap();
        let r = resolve(&[png(dir.path(), "a.png"), txt]);
        assert_eq!(r.files.len(), 1);
        assert_eq!(r.skipped.len(), 1);
    }

    #[test]
    fn nothing_supported_gives_message() {
        let dir = tempfile::tempdir().unwrap();
        let r = resolve(&[dir.path().to_path_buf()]);
        assert!(r.actions.is_empty());
        assert!(r.message.is_some());
    }

    #[test]
    fn action_ids_serialize_to_stable_strings() {
        assert_eq!(
            serde_json::to_string(&ActionId::PdfMerge).unwrap(),
            "\"pdf.merge\""
        );
        let back: ActionId = serde_json::from_str("\"image.to_jpg\"").unwrap();
        assert_eq!(back, ActionId::ImageToJpg);
    }
}
