# FileWheel

Drag-and-drop file conversion for the desktop. Drag files into the window, a wheel of actions appears under your cursor, release over the one you want. Everything runs locally — no uploads, no account, no tracking.

> **Status: early Windows prototype.** Images and PDFs only. Product name is temporary.

## What it does today

| Files | Actions |
|---|---|
| Images (JPG, PNG, WEBP, TIFF, BMP, GIF) | Convert to another format · Resize 50% · Compress (JPG/PNG) |
| PDFs | Merge (2+) · Split into pages · Rotate ↻ / ↺ · Pages to PNG / JPG |

Rules that always apply:
- **Originals are never modified.** Results are saved next to the original; name clashes become `name (2).ext`.
- Files are identified by their content, not their extension.
- Results are written to a temporary file first and only appear when complete.

## Download

Every push to `main` produces an installer under **[Releases](../../releases)** (pre-releases named *FileWheel prototype #N*).
Builds are not yet code-signed, so Windows SmartScreen shows a warning: choose **More info → Run anyway**.

Supported: Windows 10 and 11 (x64). WebView2 is required; the installer fetches it if missing.

## Project layout

```
crates/filewheel-core   Detection, action registry, safe output, image & PDF engines (no UI, fully tested)
src-tauri               Desktop shell (Tauri 2): commands, background jobs, packaging
src                     UI (React + TypeScript + Tailwind): the wheel, job list
docs                    Status, testing checklist, dependency & licence register
```

## Building locally (optional)

Requirements: Rust (stable), Node.js 22, Visual Studio Build Tools (C++), and `pdfium.dll` from
[bblanchon/pdfium-binaries](https://github.com/bblanchon/pdfium-binaries) placed at `src-tauri/pdfium/pdfium.dll`.

```bash
npm ci
npm run tauri dev      # run the app
cargo test -p filewheel-core
```

## Licence

GPL-3.0-or-later. See [LICENSE](LICENSE) and [docs/DEPENDENCIES_AND_LICENSES.md](docs/DEPENDENCIES_AND_LICENSES.md).
