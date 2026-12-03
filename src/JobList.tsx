import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { cancelJob, fileName, type JobUpdate } from "./api";

const statusStyle: Record<JobUpdate["status"], string> = {
  waiting: "text-zinc-500",
  processing: "text-sky-600 dark:text-sky-400",
  completed: "text-emerald-600 dark:text-emerald-400",
  failed: "text-red-600 dark:text-red-400",
  cancelled: "text-zinc-500",
};

export default function JobList({ jobs }: { jobs: JobUpdate[] }) {
  if (jobs.length === 0) return null;
  return (
    <ul className="space-y-2">
      {jobs.map((job) => (
        <li
          key={job.id}
          className="rounded-xl border border-zinc-200 bg-white/80 p-3 shadow-sm dark:border-zinc-800 dark:bg-zinc-900/80"
        >
          <div className="flex items-start justify-between gap-3">
            <div className="min-w-0">
              <div className="truncate text-sm font-medium">{job.label}</div>
              <div className={`text-xs ${statusStyle[job.status]}`}>{job.message}</div>
            </div>
            <div className="flex shrink-0 gap-2">
              {(job.status === "processing" || job.status === "waiting") && (
                <button
                  className="rounded-lg px-2.5 py-1 text-xs text-zinc-600 hover:bg-zinc-100 dark:text-zinc-300 dark:hover:bg-zinc-800"
                  onClick={() => cancelJob(job.id)}
                >
                  Cancel
                </button>
              )}
              {job.outputs.length > 0 && (
                <button
                  className="rounded-lg bg-zinc-900 px-2.5 py-1 text-xs text-white hover:bg-zinc-700 dark:bg-zinc-100 dark:text-zinc-900 dark:hover:bg-zinc-300"
                  onClick={() => revealItemInDir(job.outputs[0])}
                >
                  Show in folder
                </button>
              )}
            </div>
          </div>

          {(job.status === "processing" || job.status === "waiting") && (
            <div className="mt-2 h-1.5 overflow-hidden rounded-full bg-zinc-200 dark:bg-zinc-800">
              <div
                className="h-full rounded-full bg-accent transition-[width] duration-200"
                style={{ width: `${Math.round(job.progress * 100)}%` }}
              />
            </div>
          )}

          {job.outputs.length > 0 && (
            <div className="mt-2 truncate text-xs text-zinc-500">
              Saved {job.outputs.slice(0, 3).map(fileName).join(", ")}
              {job.outputs.length > 3 && ` and ${job.outputs.length - 3} more`}
            </div>
          )}
          {job.notes.map((n, i) => (
            <div key={`n${i}`} className="mt-1 text-xs text-amber-700 dark:text-amber-400">
              {n}
            </div>
          ))}
          {job.errors.map((e, i) => (
            <div key={`e${i}`} className="mt-1 text-xs text-red-600 dark:text-red-400">
              {fileName(e.path)}: {e.message}
            </div>
          ))}
        </li>
      ))}
    </ul>
  );
}
