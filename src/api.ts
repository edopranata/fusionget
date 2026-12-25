import { invoke } from "@tauri-apps/api/core";

export type Status = "queued" | "downloading" | "paused" | "completed" | "failed";

export type Language = "auto" | "en" | "id";

/** Diterjemahkan oleh `errorText`. */
export interface Failure {
  code: string;
  detail: string | null;
}

export interface Segment {
  start: number;
  current: number;
  end: number;
}

export interface Download {
  id: number;
  url: string;
  fileName: string;
  dir: string;
  total: number | null;
  downloaded: number;
  status: Status;
  error: Failure | null;
  resumable: boolean;
  connections: number;
  createdAt: number;
  completedAt: number | null;
  segments: Segment[];
  kind: "file" | "hls" | "dash";
  partsDone: number;
  partsTotal: number;
}

export interface Progress {
  id: number;
  total: number | null;
  downloaded: number;
  speed: number;
  eta: number | null;
  segments: Segment[];
  partsDone: number;
  partsTotal: number;
}

export interface Settings {
  dir: string;
  connections: number;
  maxActive: number;
  speedLimit: number;
  language: Language;
}

export interface NewDownload {
  url: string;
  dir?: string;
  fileName?: string;
  connections?: number;
  paused?: boolean;
}

export const api = {
  list: () => invoke<Download[]>("list_downloads"),
  add: (request: NewDownload) => invoke<Download>("add_download", { request }),
  pause: (id: number) => invoke<void>("pause_download", { id }),
  resume: (id: number) => invoke<void>("resume_download", { id }),
  restart: (id: number) => invoke<void>("restart_download", { id }),
  remove: (id: number, deleteFile: boolean) => invoke<void>("remove_download", { id, deleteFile }),
  pauseAll: () => invoke<void>("pause_all"),
  resumeAll: () => invoke<void>("resume_all"),
  settings: () => invoke<Settings>("get_settings"),
  systemLanguage: () => invoke<Language>("system_language"),
  updateSettings: (settings: Settings) => invoke<void>("update_settings", { settings }),
  open: (id: number) => invoke<void>("open_file", { id }),
  openMini: () => invoke<void>("open_mini"),
  closeMini: () => invoke<void>("close_mini"),
  checkUpdate: () => invoke<{ version: string } | null>("check_update"),
  installUpdate: () => invoke<void>("install_update"),
  reveal: (id: number) => invoke<void>("reveal_file", { id }),
};
