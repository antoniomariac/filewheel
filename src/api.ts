// Typed bridge to the Rust backend. Keep in sync with filewheel-core and src-tauri.
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type ActionId =
  | "image.to_jpg"
  | "image.to_png"
  | "image.to_webp"
  | "image.to_tiff"
  | "image.to_bmp"
  | "image.to_gif"
  | "image.resize_half"
  | "image.compress"
  | "pdf.merge"
  | "pdf.split"
  | "pdf.rotate_cw"
  | "pdf.rotate_ccw"
  | "pdf.to_png"
  | "pdf.to_jpg";

export interface ActionInfo {
  id: ActionId;
  label: string;
  description: string;
  icon: string;
}

export interface Resolution {
  files: { path: string; kind: string }[];
  skipped: { path: string; reason: string }[];
  actions: ActionInfo[];
  message: string | null;
  summary: string;
}

export type JobStatus = "waiting" | "processing" | "completed" | "failed" | "cancelled";

export interface JobUpdate {
  id: number;
  action: ActionId;
  label: string;
  status: JobStatus;
  progress: number;
  message: string;
  fileCount: number;
  outputs: string[];
  notes: string[];
  errors: { path: string; message: string }[];
}

export const resolveActions = (paths: string[]) => invoke<Resolution>("resolve_actions", { paths });
export const runAction = (action: ActionId, paths: string[]) => invoke<number>("run_action", { action, paths });
export const cancelJob = (id: number) => invoke<void>("cancel_job", { id });
export const onJob = (cb: (u: JobUpdate) => void): Promise<UnlistenFn> =>
  listen<JobUpdate>("job", (e) => cb(e.payload));

export const fileName = (path: string) => path.split(/[\\/]/).pop() ?? path;
