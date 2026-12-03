# Dependencies and licences

FileWheel is licensed **GPL-3.0-or-later**. Every bundled dependency must be compatible and recorded here.

## Bundled with the installer

| Component | Purpose | Licence | How it ships | Obligations |
|---|---|---|---|---|
| PDFium (via bblanchon/pdfium-binaries) | Render PDF pages to images | BSD-3-Clause / Apache-2.0 | `pdfium.dll` resource | Include licence text (`licenses/PDFium-LICENSE.txt`) |
| Tauri 2, wry, tao | Desktop shell | MIT / Apache-2.0 | Statically linked | Attribution |
| image (Rust) | Image decode/encode | MIT / Apache-2.0 | Statically linked | Attribution |
| lopdf | PDF merge/split/rotate | MIT | Statically linked | Attribution |
| pdfium-render | Rust bindings to PDFium | MIT / Apache-2.0 | Statically linked | Attribution |
| infer | Content-based type detection | MIT | Statically linked | Attribution |
| React, React DOM | UI | MIT | Bundled JS | Attribution |
| Tailwind CSS | Styling | MIT | Compiled CSS | Attribution |
| Microsoft Edge WebView2 Runtime | Web rendering | Microsoft licence | Not bundled — installed by Windows / bootstrapper | None for us |

## Not used (and why)

| Component | Reason |
|---|---|
| ImageMagick | Not needed for current formats; large. |
| libheif / x265 | HEVC patent exposure; HEIC will use Windows' own decoder (WIC). |
| FFmpeg | Video/audio deferred (ADR-003). Planned as LGPL build, separate process. |
| Non-commercial ML models | Incompatible with GPL distribution. |

## To do
- Generate a full third-party notice file automatically (`cargo-about` + npm licence report) and ship it with the installer.
- Pin the PDFium version used in CI instead of "latest".
