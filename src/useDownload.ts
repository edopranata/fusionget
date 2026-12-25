import { computed } from "vue";
import type { Download } from "./api";
import { bytes, duration } from "./format";
import { t } from "./i18n";
import { rates } from "./store";

/** 0–100, atau `null` bila ukuran akhirnya belum diketahui. */
export function percentOf({ status, total, downloaded, partsDone, partsTotal }: Download): number | null {
  if (status === "completed") return 100;
  if (partsTotal) return (partsDone / partsTotal) * 100;
  return total ? Math.min(100, (downloaded / total) * 100) : null;
}

/** Keterangan sebuah unduhan yang dipakai semua bentuk tampilan. */
export function useDownload(download: () => Download) {
  /** Semua potongan stream sudah ada; FFmpeg sedang menyatukannya. */
  const merging = computed(() => {
    const { status, partsDone, partsTotal } = download();
    return status === "downloading" && partsTotal > 0 && partsDone === partsTotal;
  });
  const percent = computed(() => {
    const value = percentOf(download());
    return value === null || merging.value ? "" : `${Math.floor(value)}%`;
  });
  const status = computed(() => (merging.value ? t.value.merging : t.value.status[download().status]));
  const size = computed(() => {
    const { downloaded, total, status, partsTotal } = download();
    if (status === "completed") return bytes(total ?? downloaded);
    if (total !== null && !partsTotal) return t.value.progress(bytes(downloaded), bytes(total));
    return downloaded ? bytes(downloaded) : "";
  });
  const rate = computed(() => {
    const { id, status } = download();
    return status === "downloading" && !merging.value ? rates.get(id) : undefined;
  });
  const speed = computed(() => (rate.value ? t.value.speed(bytes(rate.value.speed)) : ""));
  const timeLeft = computed(() => (rate.value && rate.value.eta !== null ? duration(rate.value.eta) : ""));
  const connections = computed(() => (rate.value ? download().segments.filter((s) => s.current < s.end).length : 0));
  const notResumable = computed(() => {
    const { resumable, total, status } = download();
    return !resumable && total !== null && status !== "completed";
  });
  return { percent, status, size, speed, timeLeft, connections, notResumable };
}
