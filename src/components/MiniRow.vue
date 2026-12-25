<script setup lang="ts">
import type { Download } from "../api";
import { errorText } from "../i18n";
import { useDownload } from "../useDownload";
import DownloadActions from "./DownloadActions.vue";
import SegmentBar from "./SegmentBar.vue";

const props = defineProps<{ download: Download }>();
const { percent, status, speed, timeLeft } = useDownload(() => props.download);
</script>

<template>
  <li class="mini-row">
    <div class="text">
      <span class="name" :title="download.fileName">{{ download.fileName }}</span>
      <div class="meta">
        <span v-if="speed">{{ speed }}</span>
        <span v-else class="status" :class="download.status" :title="download.error ? errorText(download.error) : undefined">{{ status }}</span>
        <span v-if="timeLeft">{{ timeLeft }}</span>
        <span class="end">{{ percent }}</span>
      </div>
      <SegmentBar :download="download" />
    </div>
    <DownloadActions :download="download" compact />
  </li>
</template>
