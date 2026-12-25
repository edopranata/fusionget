import type { Status } from "./api";

const units = ["B", "KB", "MB", "GB", "TB"];

export function bytes(value: number): string {
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit++;
  }
  const digits = unit === 0 || value >= 100 ? 0 : 1;
  return `${value.toLocaleString("id-ID", { maximumFractionDigits: digits })} ${units[unit]}`;
}

export function duration(seconds: number): string {
  if (seconds < 60) return `${seconds} dtk`;
  if (seconds < 3600) return `${Math.floor(seconds / 60)} mnt ${seconds % 60} dtk`;
  if (seconds < 86400) return `${Math.floor(seconds / 3600)} jam ${Math.floor((seconds % 3600) / 60)} mnt`;
  return "lebih dari sehari";
}

export const statusLabel: Record<Status, string> = {
  queued: "Antre",
  downloading: "Mengunduh",
  paused: "Dijeda",
  completed: "Selesai",
  failed: "Gagal",
};
