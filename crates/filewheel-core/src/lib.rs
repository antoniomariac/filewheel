//! FileWheel core: everything that does not depend on the UI or the operating system.
//!
//! * [`detect`]  – identify files by content (magic bytes), not by extension.
//! * [`actions`] – the central action registry: which actions apply to which files.
//! * [`output`]  – safe output handling: never overwrite, collision-free names, atomic writes.
//! * [`image_ops`] / [`pdf_ops`] – the processing engines.
//! * [`execute`] – run one action over a batch of files.

pub mod actions;
pub mod detect;
pub mod error;
pub mod image_ops;
pub mod output;
pub mod pdf_ops;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use serde::Serialize;

pub use actions::{resolve, ActionId, ActionInfo, Resolution};
pub use error::{Error, Result};

/// Everything an action needs from its environment.
pub struct Context {
    /// Path to `pdfium.dll` (or the platform equivalent). `None` disables PDF rendering.
    pub pdfium_library: Option<PathBuf>,
    /// Set to `true` to ask the running action to stop at the next safe point.
    pub cancel: Arc<AtomicBool>,
    /// Progress callback: fraction 0.0–1.0 and a short human-readable message.
    pub progress: Box<dyn Fn(f32, &str) + Send + Sync>,
}

impl Context {
    pub fn new() -> Self {
        Self {
            pdfium_library: None,
            cancel: Arc::new(AtomicBool::new(false)),
            progress: Box::new(|_, _| {}),
        }
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    fn report(&self, fraction: f32, message: &str) {
        (self.progress)(fraction.clamp(0.0, 1.0), message);
    }
}

impl Default for Context {
    fn default() -> Self {
        Self::new()
    }
}

/// A file that could not be processed, with a message suitable for the user.
#[derive(Debug, Clone, Serialize)]
pub struct FileError {
    pub path: PathBuf,
    pub message: String,
}

/// Result of running an action over a batch.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Outcome {
    /// Files created by the action.
    pub outputs: Vec<PathBuf>,
    /// Non-fatal remarks (e.g. "only the first frame of an animated GIF was converted").
    pub notes: Vec<String>,
    /// Per-file failures. Other files in the batch are still processed.
    pub errors: Vec<FileError>,
    pub cancelled: bool,
}

/// Run `action` over `files`. Per-file failures are collected in [`Outcome::errors`];
/// only problems that affect the whole batch are returned as `Err`.
pub fn execute(action: ActionId, files: &[PathBuf], ctx: &Context) -> Result<Outcome> {
    let mut outcome = Outcome::default();
    if files.is_empty() {
        return Err(Error::Unsupported("No files were provided.".into()));
    }

    // Batch-level actions (several inputs → one output).
    if action == ActionId::PdfMerge {
        ctx.report(0.0, "Merging PDFs");
        let out = pdf_ops::merge(files, ctx)?;
        outcome.outputs.push(out);
        ctx.report(1.0, "Done");
        return Ok(outcome);
    }

    let total = files.len() as f32;
    for (index, file) in files.iter().enumerate() {
        if ctx.is_cancelled() {
            outcome.cancelled = true;
            break;
        }
        let name = display_name(file);
        ctx.report(index as f32 / total, &format!("Processing {name}"));
        match execute_one(action, file, ctx) {
            Ok((outputs, notes)) => {
                outcome.outputs.extend(outputs);
                for note in notes {
                    outcome.notes.push(format!("{name}: {note}"));
                }
            }
            Err(Error::Cancelled) => {
                outcome.cancelled = true;
                break;
            }
            Err(err) => outcome.errors.push(FileError {
                path: file.clone(),
                message: err.to_string(),
            }),
        }
    }
    ctx.report(
        1.0,
        if outcome.cancelled {
            "Cancelled"
        } else {
            "Done"
        },
    );
    Ok(outcome)
}

type Single = (Vec<PathBuf>, Vec<String>);

fn execute_one(action: ActionId, file: &Path, ctx: &Context) -> Result<Single> {
    use ActionId::*;
    match action {
        ImageToJpg | ImageToPng | ImageToWebp | ImageToTiff | ImageToBmp | ImageToGif => {
            let target = action.image_target().expect("image conversion action");
            let (out, notes) = image_ops::convert(file, target)?;
            Ok((vec![out], notes))
        }
        ImageResizeHalf => {
            let (out, notes) = image_ops::resize_half(file)?;
            Ok((vec![out], notes))
        }
        ImageCompress => match image_ops::compress(file)? {
            image_ops::CompressResult::Written(out, notes) => Ok((vec![out], notes)),
            image_ops::CompressResult::NotSmaller => Ok((
                vec![],
                vec!["already well optimised — a smaller file could not be produced, so nothing was saved".into()],
            )),
        },
        PdfSplit => Ok((pdf_ops::split(file, ctx)?, vec![])),
        PdfRotateClockwise => Ok((vec![pdf_ops::rotate(file, 90)?], vec![])),
        PdfRotateCounterClockwise => Ok((vec![pdf_ops::rotate(file, 270)?], vec![])),
        PdfToPng | PdfToJpg => {
            let lib = ctx.pdfium_library.as_deref().ok_or_else(|| {
                Error::Unsupported("The PDF rendering component (PDFium) is not available.".into())
            })?;
            let fmt = if action == PdfToPng {
                image_ops::ImageTarget::Png
            } else {
                image_ops::ImageTarget::Jpeg
            };
            Ok((pdf_ops::to_images(file, fmt, lib, ctx)?, vec![]))
        }
        PdfMerge => unreachable!("handled as a batch action"),
    }
}

pub(crate) fn display_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}
