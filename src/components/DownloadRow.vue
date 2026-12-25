<script setup lang="ts">
import type { Download } from "../api";
import { errorText, t } from "../i18n";
import { useDownload } from "../useDownload";
import DownloadActions from "./DownloadActions.vue";
import DownloadName from "./DownloadName.vue";
import FileIcon from "./FileIcon.vue";
import SegmentBar from "./SegmentBar.vue";

const props = defineProps<{ download: Download }>();
const emit = defineEmits<{ remove: [] }>();
const { percent, status, size, speed, timeLeft, connections, notResumable } = useDownload(() => props.download);
</script>

<template>
  <li class="download">
    <div class="head">
      <FileIcon :download="download" />
      <DownloadName :download="download" />
      <DownloadActions :download="download" @remove="emit('remove')" />
    </div>
    <SegmentBar :download="download" />
    <div class="meta">
      <span class="status" :class="download.status">{{ status }}</span>
      <span v-if="size">{{ size }}</span>
      <span v-if="percent && download.status !== 'completed'">{{ percent }}</span>
      <span v-if="speed">{{ speed }}</span>
      <span v-if="timeLeft">{{ t.remaining(timeLeft) }}</span>
      <span v-if="connections">{{ t.activeSegments(connections) }}</span>
      <span v-if="notResumable">{{ t.notResumable }}</span>
    </div>
    <p v-if="download.error" class="error">{{ errorText(download.error) }}</p>
  </li>
</template>
