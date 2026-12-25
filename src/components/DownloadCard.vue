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
const { percent, status, size, speed, timeLeft, notResumable } = useDownload(() => props.download);
</script>

<template>
  <li class="card">
    <div class="head">
      <FileIcon :download="download" />
      <DownloadActions :download="download" @remove="emit('remove')" />
    </div>
    <DownloadName :download="download" />
    <p v-if="download.error" class="error">{{ errorText(download.error) }}</p>
    <div class="bottom">
      <div class="meta">
        <span class="status" :class="download.status">{{ status }}</span>
        <span v-if="download.status !== 'completed'" class="end">{{ percent }}</span>
      </div>
      <SegmentBar :download="download" />
      <div class="meta">
        <span>{{ size }}</span>
        <span v-if="speed" class="end">{{ speed }}</span>
        <span v-if="timeLeft">{{ t.remaining(timeLeft) }}</span>
        <span v-if="notResumable">{{ t.notResumable }}</span>
      </div>
    </div>
  </li>
</template>
