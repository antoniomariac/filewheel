//! Desktop shell: exposes the core to the UI and runs jobs in the background
//! so the window never freezes.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use filewheel_core::{ActionId, Context, FileError, Resolution};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Default)]
struct Jobs {
    next_id: AtomicU64,
    cancel_flags: Mutex<HashMap<u64, Arc<AtomicBool>>>,
}

/// Sent to the UI on the `job` event whenever a job changes.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct JobUpdate {
    id: u64,
    action: ActionId,
    label: String,
    /// waiting | processing | completed | failed | cancelled
    status: &'static str,
    progress: f32,
    message: String,
    file_count: usize,
    outputs: Vec<PathBuf>,
    notes: Vec<String>,
    errors: Vec<FileError>,
}

#[tauri::command]
async fn resolve_actions(paths: Vec<PathBuf>) -> Resolution {
    filewheel_core::resolve(&paths)
}

#[tauri::command]
async fn run_action(
    app: AppHandle,
    jobs: State<'_, Jobs>,
    action: ActionId,
    paths: Vec<PathBuf>,
) -> Result<u64, String> {
    // Re-validate on the backend: never trust the UI's view of what is allowed.
    let resolution = filewheel_core::resolve(&paths);
    if !resolution.actions.iter().any(|a| a.id == action) {
        return Err("That action isn't available for these files.".into());
    }
    let files: Vec<PathBuf> = resolution.files.into_iter().map(|f| f.path).collect();

    let id = jobs.next_id.fetch_add(1, Ordering::Relaxed) + 1;
    let cancel = Arc::new(AtomicBool::new(false));
    jobs.cancel_flags.lock().unwrap().insert(id, cancel.clone());

    let info = action.info();
    let label = format!("{} · {}", info.description, resolution.summary);
    let base = JobUpdate {
        id,
        action,
        label,
        status: "waiting",
        progress: 0.0,
        message: "Waiting".into(),
        file_count: files.len(),
        outputs: vec![],
        notes: vec![],
        errors: vec![],
    };
    let _ = app.emit("job", &base);

    let pdfium = pdfium_path(&app);
    std::thread::spawn(move || {
        let progress_app = app.clone();
        let progress_base = base.clone();
        let ctx = Context {
            pdfium_library: pdfium,
            cancel,
            progress: Box::new(move |fraction, message| {
                let mut update = progress_base.clone();
                update.status = "processing";
                update.progress = fraction;
                update.message = message.to_string();
                let _ = progress_app.emit("job", &update);
            }),
        };

        let mut done = base.clone();
        done.progress = 1.0;
        match filewheel_core::execute(action, &files, &ctx) {
            Ok(outcome) => {
                done.status = if outcome.cancelled {
                    "cancelled"
                } else if outcome.outputs.is_empty() && !outcome.errors.is_empty() {
                    "failed"
                } else {
                    "completed"
                };
                done.message = match done.status {
                    "cancelled" => "Cancelled".into(),
                    "failed" => "Nothing could be processed".into(),
                    _ if outcome.errors.is_empty() => "Done".into(),
                    _ => format!("Done with {} problem(s)", outcome.errors.len()),
                };
                done.outputs = outcome.outputs;
                done.notes = outcome.notes;
                done.errors = outcome.errors;
            }
            Err(err) => {
                done.status = if matches!(err, filewheel_core::Error::Cancelled) {
                    "cancelled"
                } else {
                    "failed"
                };
                done.message = err.to_string();
            }
        }
        let _ = app.emit("job", &done);
        if let Some(jobs) = app.try_state::<Jobs>() {
            jobs.cancel_flags.lock().unwrap().remove(&id);
        }
    });

    Ok(id)
}

#[tauri::command]
fn cancel_job(jobs: State<'_, Jobs>, id: u64) {
    if let Some(flag) = jobs.cancel_flags.lock().unwrap().get(&id) {
        flag.store(true, Ordering::Relaxed);
    }
}

/// PDFium ships next to the app as a bundled resource.
fn pdfium_path(app: &AppHandle) -> Option<PathBuf> {
    let name = if cfg!(windows) {
        "pdfium.dll"
    } else if cfg!(target_os = "macos") {
        "libpdfium.dylib"
    } else {
        "libpdfium.so"
    };
    let candidates = [
        app.path().resource_dir().ok().map(|d| d.join(name)),
        app.path()
            .resource_dir()
            .ok()
            .map(|d| d.join("pdfium").join(name)),
        std::env::var_os("FILEWHEEL_PDFIUM").map(PathBuf::from),
    ];
    candidates.into_iter().flatten().find(|p| p.is_file())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(Jobs::default())
        .invoke_handler(tauri::generate_handler![
            resolve_actions,
            run_action,
            cancel_job
        ])
        .run(tauri::generate_context!())
        .expect("error while running FileWheel");
}
