<script setup lang="ts">
import { computed } from "vue";
import { api, type Download } from "../api";
import { bytes, duration } from "../format";
import { errorText, t } from "../i18n";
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
  return t.value.progress(bytes(downloaded), bytes(total), percent);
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
          <button @click="attempt(() => api.open(id))">{{ t.open }}</button>
          <button @click="attempt(() => api.reveal(id))">{{ t.showInFolder }}</button>
        </template>
        <button v-if="download.status === 'downloading' || download.status === 'queued'" @click="attempt(() => api.pause(id))">
          {{ t.pause }}
        </button>
        <button v-if="download.status === 'paused' || download.status === 'failed'" @click="attempt(() => api.resume(id))">
          {{ download.status === "failed" ? t.retry : t.resume }}
        </button>
        <button v-if="download.status === 'failed'" @click="attempt(() => api.restart(id))">{{ t.startOver }}</button>
        <button @click="emit('remove')">{{ t.remove }}</button>
      </div>
    </div>
    <SegmentBar :download="download" />
    <div class="meta">
      <span class="status" :class="download.status">{{ merging ? t.merging : t.status[download.status] }}</span>
      <span v-if="size">{{ size }}</span>
      <template v-if="download.status === 'downloading' && rate && !merging">
        <span>{{ t.speed(bytes(rate.speed)) }}</span>
        <span v-if="rate.eta !== null">{{ t.remaining(duration(rate.eta)) }}</span>
        <span v-if="connections">{{ t.activeSegments(connections) }}</span>
      </template>
      <span v-if="!download.resumable && download.total !== null && download.status !== 'completed'">
        {{ t.notResumable }}
      </span>
    </div>
    <p v-if="download.error" class="error">{{ errorText(download.error) }}</p>
  </li>
</template>
