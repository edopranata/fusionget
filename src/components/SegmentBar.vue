<script setup lang="ts">
import { computed } from "vue";
import type { Download } from "../api";

const props = defineProps<{ download: Download }>();

const percent = computed(() => {
  const { status, total, downloaded, partsDone, partsTotal } = props.download;
  if (status === "completed") return 100;
  if (partsTotal) return (partsDone / partsTotal) * 100;
  return total ? Math.min(100, (downloaded / total) * 100) : 0;
});
/** Tiap koneksi digambar di posisinya sendiri di dalam file. */
const parts = computed(() => {
  const { segments, total, status } = props.download;
  if (!total || !segments.length || status === "completed") return [{ left: 0, width: percent.value }];
  return segments.map((s) => ({ left: (s.start / total) * 100, width: ((s.current - s.start) / total) * 100 }));
});
const unknown = computed(() => props.download.status === "downloading" && !props.download.total && !props.download.partsTotal);
</script>

<template>
  <div
    class="bar"
    :class="[download.status, { unknown }]"
    role="progressbar"
    aria-valuemin="0"
    aria-valuemax="100"
    :aria-valuenow="unknown ? undefined : Math.floor(percent)"
  >
    <i v-for="part in parts" :key="part.left" :style="{ left: part.left + '%', width: part.width + '%' }" />
  </div>
</template>
