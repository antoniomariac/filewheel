# Development status

_Last updated: 2026-12-03_

## Current milestone
**P1 — Windows prototype (in-window drag-and-drop).** See TECHNICAL_DECISIONS ADR-001…006 in the Claude Project.

## Completed
- Core crate: content-based detection, data-driven action registry, safe output layer, image engine, PDF engine (merge/split/rotate via lopdf, render via PDFium).
- Desktop shell: background jobs with progress, cancellation, per-file errors; backend re-validates every action.
- UI: wheel under the cursor while dragging into the window; job list; "Choose files…" keyboard-accessible fallback.
- CI: Windows build, tests, installer published as a GitHub pre-release.

## Verification state

| Area | State |
|---|---|
| Core logic (images, PDF structure, safe output) | **Tested** — 20 automated tests pass on Linux and Windows (CI) |
| PDFium rendering | **Tested** on Windows CI (renders at 150 DPI) |
| Desktop shell build + installer | **Tested** — Windows CI builds a 5.8 MB NSIS installer (prototype-1) |
| Drag interaction, DPI, multi-monitor | **Untested** — needs the manual checklist (docs/TESTING.md) on a real PC |
| Windows 10 | **Untested** |

## Known limitations
- Metadata (EXIF/GPS) is not copied to converted images (privacy-friendly, but PRD says "preserve where possible" — decision pending).
- WEBP output is lossless only (larger files).
- Animated GIFs: only the first frame is used (a note is shown).
- PDF merge drops bookmarks, form fields and attachments.
- Split re-reads the whole document per page (slow for very large PDFs).
- HEIC, folders and virtual files (e.g. Outlook attachments) not supported yet.
- Unsigned installer (SmartScreen warning).

## Next recommended actions
1. Owner runs the manual checklist on Windows 11 (and Windows 10 if possible).
2. Fix issues found; decide EXIF policy.
3. Then: PDF compression, images → PDF, HEIC via WIC, output folder setting.
4. Apply for SignPath Foundation signing after the first tagged release.
