import { useEffect, useRef, useState } from "react";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { open } from "@tauri-apps/plugin-dialog";
import { onJob, resolveActions, runAction, type JobUpdate, type Resolution } from "./api";
import Wheel, { OUTER, hitTest } from "./Wheel";
import JobList from "./JobList";

interface Drag {
  cx: number; // wheel centre (fixed where the drag entered, kept inside the window)
  cy: number;
  paths: string[];
  resolution: Resolution | null;
  hovered: number | null;
  token: number;
}

const MARGIN = 12;
const clampCentre = (x: number, y: number) => ({
  cx: Math.min(Math.max(x, OUTER + MARGIN), Math.max(OUTER + MARGIN, window.innerWidth - OUTER - MARGIN)),
  cy: Math.min(Math.max(y, OUTER + MARGIN), Math.max(OUTER + MARGIN, window.innerHeight - OUTER - MARGIN)),
});
// Tauri reports drag positions in physical pixels; the DOM works in CSS pixels.
const toCss = (p: { x: number; y: number }) => ({ x: p.x / window.devicePixelRatio, y: p.y / window.devicePixelRatio });

export default function App() {
  const [drag, setDrag] = useState<Drag | null>(null);
  const dragRef = useRef<Drag | null>(null);
  dragRef.current = drag;
  const [jobs, setJobs] = useState<JobUpdate[]>([]);
  const [picked, setPicked] = useState<{ paths: string[]; resolution: Resolution } | null>(null);
  const [error, setError] = useState<string | null>(null);
  const tokenRef = useRef(0);

  // Job progress from the backend.
  useEffect(() => {
    const un = onJob((u) =>
      setJobs((prev) => {
        const i = prev.findIndex((j) => j.id === u.id);
        if (i === -1) return [u, ...prev].slice(0, 50);
        // Ignore late progress events after the job has finished.
        if (prev[i].status !== "processing" && prev[i].status !== "waiting" && u.status === "processing") return prev;
        const next = prev.slice();
        next[i] = u;
        return next;
      }),
    );
    return () => void un.then((f) => f());
  }, []);

  const start = async (actionId: Resolution["actions"][number]["id"], paths: string[]) => {
    try {
      setError(null);
      await runAction(actionId, paths);
    } catch (e) {
      setError(String(e));
    }
  };

  // Native drag-and-drop from Explorer into the window.
  useEffect(() => {
    const un = getCurrentWebview().onDragDropEvent((event) => {
      const p = event.payload;
      if (p.type === "enter") {
        const pos = toCss(p.position);
        const { cx, cy } = clampCentre(pos.x, pos.y);
        const token = ++tokenRef.current;
        setPicked(null);
        setDrag({ cx, cy, paths: p.paths, resolution: null, hovered: null, token });
        resolveActions(p.paths)
          .then((resolution) =>
            setDrag((d) => (d && d.token === token ? { ...d, resolution } : d)),
          )
          .catch((e) => setError(String(e)));
      } else if (p.type === "over") {
        const pos = toCss(p.position);
        setDrag((d) => {
          if (!d) return d;
          const n = d.resolution?.message ? 0 : (d.resolution?.actions.length ?? 0);
          const hovered = hitTest(d.cx, d.cy, pos.x, pos.y, n);
          return hovered === d.hovered ? d : { ...d, hovered };
        });
      } else if (p.type === "drop") {
        const d = dragRef.current;
        setDrag(null);
        if (!d?.resolution || d.resolution.message) return;
        const pos = toCss(p.position);
        const index = hitTest(d.cx, d.cy, pos.x, pos.y, d.resolution.actions.length);
        if (index === null) return; // released in the centre or far away = cancel
        void start(d.resolution.actions[index].id, d.paths);
      } else {
        setDrag(null); // leave
      }
    });
    return () => void un.then((f) => f());
  }, []);

  const chooseFiles = async () => {
    const selected = await open({
      multiple: true,
      directory: false,
      filters: [
        { name: "Images and PDFs", extensions: ["jpg", "jpeg", "png", "webp", "tif", "tiff", "bmp", "gif", "pdf"] },
        { name: "All files", extensions: ["*"] },
      ],
    });
    if (!selected) return;
    const paths = Array.isArray(selected) ? selected : [selected];
    if (paths.length === 0) return;
    setPicked({ paths, resolution: await resolveActions(paths) });
  };

  return (
    <div className="relative flex h-full flex-col">
      <header className="flex items-center justify-between border-b border-zinc-200 px-5 py-3 dark:border-zinc-800">
        <div className="flex items-center gap-2">
          <div className="h-6 w-6 rounded-full border-[5px] border-accent" aria-hidden />
          <h1 className="text-base font-semibold tracking-tight">FileWheel</h1>
          <span className="rounded-md bg-zinc-200 px-1.5 py-0.5 text-[10px] font-medium uppercase text-zinc-600 dark:bg-zinc-800 dark:text-zinc-400">
            prototype
          </span>
        </div>
        <button
          className="rounded-lg bg-zinc-900 px-3 py-1.5 text-sm text-white hover:bg-zinc-700 focus:outline-none focus-visible:ring-2 focus-visible:ring-accent dark:bg-zinc-100 dark:text-zinc-900 dark:hover:bg-zinc-300"
          onClick={chooseFiles}
        >
          Choose files…
        </button>
      </header>

      <main className="flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto px-5 py-5">
        <section
          className={`flex shrink-0 flex-col items-center justify-center rounded-2xl border-2 border-dashed px-6 text-center transition-colors ${
            drag ? "border-accent/60 bg-accent/5" : "border-zinc-300 dark:border-zinc-700"
          } ${jobs.length ? "py-8" : "flex-1 py-16"}`}
        >
          <p className="text-lg font-medium">Drag images or PDFs here</p>
          <p className="mt-1 max-w-md text-sm text-zinc-500">
            A wheel appears under your cursor. Release over an action to run it — or in the centre to cancel.
            Results are saved next to the originals; originals are never changed.
          </p>
        </section>

        {error && (
          <div className="rounded-xl border border-red-300 bg-red-50 px-3 py-2 text-sm text-red-700 dark:border-red-900 dark:bg-red-950 dark:text-red-300">
            {error}
          </div>
        )}

        {picked && (
          <section className="rounded-2xl border border-zinc-200 bg-white p-4 dark:border-zinc-800 dark:bg-zinc-900">
            <div className="mb-3 flex items-center justify-between">
              <div className="text-sm font-medium">{picked.resolution.summary}</div>
              <button className="text-xs text-zinc-500 hover:underline" onClick={() => setPicked(null)}>
                Close
              </button>
            </div>
            {picked.resolution.message ? (
              <p className="text-sm text-zinc-600 dark:text-zinc-400">{picked.resolution.message}</p>
            ) : (
              <div className="flex flex-wrap gap-2">
                {picked.resolution.actions.map((a) => (
                  <button
                    key={a.id}
                    title={a.description}
                    className="rounded-lg border border-zinc-300 px-3 py-1.5 text-sm hover:border-accent hover:bg-accent/10 focus:outline-none focus-visible:ring-2 focus-visible:ring-accent dark:border-zinc-700"
                    onClick={() => {
                      void start(a.id, picked.paths);
                      setPicked(null);
                    }}
                  >
                    {a.description}
                  </button>
                ))}
              </div>
            )}
            {picked.resolution.skipped.length > 0 && (
              <p className="mt-3 text-xs text-amber-700 dark:text-amber-400">
                {picked.resolution.skipped.length} file(s) will be skipped: {picked.resolution.skipped[0].reason}
              </p>
            )}
          </section>
        )}

        <JobList jobs={jobs} />
      </main>

      {drag && (
        <div className="pointer-events-none absolute inset-0 bg-zinc-950/10 dark:bg-black/30">
          <Wheel
            x={drag.cx}
            y={drag.cy}
            actions={drag.resolution ? drag.resolution.actions : null}
            hovered={drag.hovered}
            summary={drag.resolution?.summary ?? "Reading files…"}
            message={drag.resolution?.message ?? null}
            skipped={drag.resolution?.skipped.length ?? 0}
          />
        </div>
      )}
    </div>
  );
}
