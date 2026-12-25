<script setup lang="ts">
import { Check, Copy, X } from "@lucide/vue";
import { computed, ref } from "vue";
import type { Download } from "../api";
import { bytes, dateTime } from "../format";
import { errorText, t } from "../i18n";
import { close } from "../selection";
import { attempt, history } from "../store";
import { useDownload } from "../useDownload";
import DownloadActions from "./DownloadActions.vue";
import FileIcon from "./FileIcon.vue";
import SpeedChart from "./SpeedChart.vue";

const props = defineProps<{ download: Download }>();
const emit = defineEmits<{ remove: [] }>();
const { percent, status, size, timeLeft } = useDownload(() => props.download);

const samples = computed(() => history.get(props.download.id) ?? []);
const facts = computed(() => {
  const d = props.download;
  const c = t.value.columns;
  const rows: [string, string][] = [
    [c.progress, [status.value, d.status === "completed" ? "" : percent.value].filter(Boolean).join(" · ")],
    [c.size, size.value],
    [c.timeLeft, timeLeft.value],
    [t.value.saveIn, d.dir],
    [c.added, dateTime(d.createdAt)],
    [t.value.finishedAt, d.completedAt ? dateTime(d.completedAt) : ""],
    [t.value.connections, String(d.connections)],
    [t.value.streamType, d.kind === "file" ? "" : d.kind.toUpperCase()],
    [t.value.parts, d.partsTotal ? t.value.progress(String(d.partsDone), String(d.partsTotal)) : ""],
    [t.value.resumable, d.kind === "file" && d.total !== null ? (d.resumable ? t.value.yes : t.value.no) : ""],
  ];
  return rows.filter(([, value]) => value);
});
const segments = computed(() =>
  props.download.status === "completed"
    ? []
    : props.download.segments.map((s) => ({ ...s, percent: s.end > s.start ? ((s.current - s.start) / (s.end - s.start)) * 100 : 100 })),
);

const copied = ref(false);
const copy = () =>
  attempt(async () => {
    await navigator.clipboard.writeText(props.download.url);
    copied.value = true;
    setTimeout(() => (copied.value = false), 1500);
  });
</script>

<template>
  <section class="detail" :aria-label="t.details" @keydown.esc="close">
    <div class="head">
      <FileIcon :download="download" />
      <strong :title="download.fileName">{{ download.fileName }}</strong>
      <DownloadActions :download="download" @remove="emit('remove')" />
      <button class="icon close" :aria-label="t.closeDetails" :title="t.closeDetails" @click="close"><X /></button>
    </div>
    <div class="body">
      <div>
        <p v-if="download.error" class="error">{{ errorText(download.error) }}</p>
        <dl>
          <dt>URL</dt>
          <dd class="url">
            <span :title="download.url">{{ download.url }}</span>
            <button class="icon" :aria-label="t.copyUrl" :title="copied ? t.copied : t.copyUrl" @click="copy">
              <Check v-if="copied" /><Copy v-else />
            </button>
            <span class="hidden" role="status">{{ copied ? t.copied : "" }}</span>
          </dd>
          <template v-for="[label, value] in facts" :key="label">
            <dt>{{ label }}</dt>
            <dd>{{ value }}</dd>
          </template>
        </dl>
      </div>
      <div v-if="samples.length > 1 || segments.length" class="live">
        <SpeedChart v-if="samples.length > 1" :samples="samples" />
        <table v-if="segments.length" class="segments">
          <thead>
            <tr>
              <th scope="col">{{ t.segment }}</th>
              <th scope="col">{{ t.columns.progress }}</th>
              <th scope="col" class="number">{{ t.columns.size }}</th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="(s, index) in segments" :key="s.start">
              <td>{{ index + 1 }}</td>
              <td>
                <span class="cell">
                  <span class="bar" :class="download.status"><i :style="{ left: 0, width: s.percent + '%' }" /></span>
                  <span>{{ Math.floor(s.percent) }}%</span>
                </span>
              </td>
              <td class="number">{{ t.progress(bytes(s.current - s.start), bytes(s.end - s.start)) }}</td>
            </tr>
          </tbody>
        </table>
      </div>
    </div>
  </section>
</template>
