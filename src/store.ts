import { listen } from "@tauri-apps/api/event";
import { computed, reactive, ref } from "vue";
import { api, type Download, type Failure, type Progress } from "./api";

export const downloads = reactive(new Map<number, Download>());
export const rates = reactive(new Map<number, { speed: number; eta: number | null }>());
export interface Sample {
  at: number;
  speed: number;
}
export const HISTORY_MS = 60_000;
/** Kecepatan satu menit terakhir tiap unduhan yang sedang berjalan. */
export const history = reactive(new Map<number, Sample[]>());
export const failure = ref<Failure>();

export const sorted = computed(() => [...downloads.values()].sort((a, b) => b.id - a.id));
export const totalSpeed = computed(() => [...rates.values()].reduce((sum, r) => sum + r.speed, 0));

/** Perintah aplikasi menolak dengan `Failure`; plugin dan browser dengan teks atau Error. */
export function toFailure(error: unknown): Failure {
  if (typeof error === "object" && error && "code" in error) return error as Failure;
  return { code: "other", detail: String(error) };
}

/** Menjalankan aksi dan menampilkan pesan bila gagal. */
export async function attempt(action: () => Promise<unknown>): Promise<boolean> {
  try {
    await action();
    failure.value = undefined;
    return true;
  } catch (error) {
    failure.value = toFailure(error);
    return false;
  }
}

function update(download: Download) {
  downloads.set(download.id, download);
  if (download.status !== "downloading") forget(download.id);
}

function forget(id: number) {
  rates.delete(id);
  history.delete(id);
}

async function reload() {
  const list = await api.list();
  downloads.clear();
  list.forEach(update);
}

export async function connect() {
  await Promise.all([
    listen<Download>("download-updated", (e) => update(e.payload)),
    listen<number>("download-removed", (e) => {
      downloads.delete(e.payload);
      forget(e.payload);
    }),
    listen<Progress>("download-progress", ({ payload: p }) => {
      const download = downloads.get(p.id);
      if (!download || download.status !== "downloading") return;
      download.downloaded = p.downloaded;
      download.total = p.total;
      download.segments = p.segments;
      download.partsDone = p.partsDone;
      download.partsTotal = p.partsTotal;
      rates.set(p.id, { speed: p.speed, eta: p.eta });
      const at = Date.now();
      const recent = (history.get(p.id) ?? []).filter((s) => at - s.at < HISTORY_MS);
      history.set(p.id, [...recent, { at, speed: p.speed }]);
    }),
    listen("downloads-stale", () => attempt(reload)),
  ]);
  await reload();
}
