# Testing

## Automated

`cargo test -p filewheel-core` — runs on every push (Windows runner) and covers:

- Detection by content (a PNG named `.jpg` is detected as PNG; text files and folders are rejected).
- Action registry (no "convert to the same format"; ≤ 8 wheel segments; unsupported files skipped with a reason).
- Safe output (never overwrites, collision numbering, no leftovers after a failed write, original byte-identical).
- Images: every format conversion decodes back at the right size; transparency → white for JPG; resize halves; compress produces a smaller file or nothing; corrupt input fails cleanly.
- PDF: merge keeps order, page count and *inherited* page sizes; split = one file per page; rotation accumulates; invalid PDFs fail without output; PDFium renders pages at 150 DPI (Windows CI only).

## Manual checklist — Windows prototype

Record results in DEVELOPMENT_STATUS.md. Mark each: ✅ pass · ❌ fail (describe) · ➖ not tested.

### Install
1. Download the latest *FileWheel prototype* installer from Releases and run it (SmartScreen: More info → Run anyway).
2. App starts from the Start menu; window title "FileWheel".

### Drag interaction
3. Drag **one PNG** from Explorer into the window → wheel appears under the cursor within a moment; centre says "1 image".
4. Move over segments → the segment highlights and the centre shows its description.
5. Release on **JPG** → job appears, completes, "Show in folder" opens Explorer with the new file selected.
6. **Critical:** the original PNG is still in its original folder afterwards (drag must never *move* the file). Repeat dragging from the same drive and from another drive/USB stick.
7. Release in the **centre** → nothing happens. Drag back out of the window → wheel disappears.
8. Drag **5 mixed images** (JPG, PNG, WEBP) → one job, all converted.
9. Drag an image **and** a PDF together → wheel shows the "one type at a time" message; releasing does nothing.
10. Drag a `.txt` or a folder → message explains it's not supported.
11. Drag from the **Desktop**, from Explorer's **Home/Recent** view, and from a **zip opened in Explorer**.

### Results
12. Convert the same file twice → second result is named `name (2).ext`.
13. Phone photo (JPG, portrait) → converted PNG is upright.
14. PNG with transparency → JPG has a white background and a note says so.
15. Compress a large JPG → smaller file + "% smaller" note. Compress an already small PNG → note says nothing was saved.
16. PDFs: merge 2 PDFs (order = drag order), split a 3-page PDF, rotate, pages → PNG. Open each result in Edge.
17. Password-protected PDF → clear error, no output.
18. File in a read-only/protected folder (e.g. `C:\Program Files`) → clear "permission denied" error.

### Display & system
19. Windows display scale 100%, 125%, 150% → wheel appears exactly under the cursor.
20. Two monitors with different scaling → move the window to each, repeat step 3.
21. Light and dark mode.
22. "Choose files…" button → file picker → action buttons work (keyboard: Tab + Enter).
23. Large batch (50+ images) → window stays responsive; Cancel stops the job.
24. Windows 10 machine (if available) → steps 1–5.
