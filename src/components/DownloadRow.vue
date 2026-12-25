<script setup lang="ts">
import { computed } from "vue";
import { api, type Download } from "../api";
import { bytes, duration, statusLabel } from "../format";
import { attempt, rates } from "../store";
import SegmentBar from "./SegmentBar.vue";

const props = defineProps<{ download: Download }>();
const emit = defineEmits<{ remove: [] }>();

const id = computed(() => props.download.id);
const rate = computed(() => rates.get(id.value));
const size = computed(() => {
  const { downloaded, total, status, partsDone, partsTotal } = props.download;
  if (status === "completed") return bytes(total ?? downloaded);
  if (partsTotal) return `${bytes(downloaded)} (${Math.floor((partsDone / partsTotal) * 100)}%)`;
  if (total === null) return downloaded ? bytes(downloaded) : "";
  const percent = total ? Math.floor((downloaded / total) * 100) : 0;
  return `${bytes(downloaded)} dari ${bytes(total)} (${percent}%)`;
});
/** Semua potongan stream sudah ada; FFmpeg sedang menyatukannya. */
const merging = computed(() => {
  const { status, partsDone, partsTotal } = props.download;
  return status === "downloading" && partsTotal > 0 && partsDone === partsTotal;
});
const connections = computed(() => props.download.segments.filter((s) => s.current < s.end).length);
</script>

<template>
  <li class="download">
    <div class="head">
      <strong :title="download.url">{{ download.fileName }}</strong>
      <div class="actions">
        <template v-if="download.status === 'completed'">
          <button @click="attempt(() => api.open(id))">Buka</button>
          <button @click="attempt(() => api.reveal(id))">Lihat folder</button>
        </template>
        <button v-if="download.status === 'downloading' || download.status === 'queued'" @click="attempt(() => api.pause(id))">
          Jeda
        </button>
        <button v-if="download.status === 'paused' || download.status === 'failed'" @click="attempt(() => api.resume(id))">
          {{ download.status === "failed" ? "Coba lagi" : "Lanjutkan" }}
        </button>
        <button v-if="download.status === 'failed'" @click="attempt(() => api.restart(id))">Mulai ulang</button>
        <button @click="emit('remove')">Hapus</button>
      </div>
    </div>
    <SegmentBar :download="download" />
    <div class="meta">
      <span class="status" :class="download.status">{{ merging ? "Menggabungkan" : statusLabel[download.status] }}</span>
      <span v-if="size">{{ size }}</span>
      <template v-if="download.status === 'downloading' && rate && !merging">
        <span>{{ bytes(rate.speed) }}/dtk</span>
        <span v-if="rate.eta !== null">sisa {{ duration(rate.eta) }}</span>
        <span v-if="connections">{{ connections }} segmen aktif</span>
      </template>
      <span v-if="!download.resumable && download.total !== null && download.status !== 'completed'">
        Server tidak mendukung lanjutkan
      </span>
    </div>
    <p v-if="download.error" class="error">{{ download.error }}</p>
  </li>
</template>
