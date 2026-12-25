<script setup lang="ts">
import { computed } from "vue";
import type { Download } from "../api";
import { dateTime } from "../format";
import { errorText, t } from "../i18n";
import { useDownload } from "../useDownload";
import DownloadActions from "./DownloadActions.vue";
import DownloadName from "./DownloadName.vue";
import FileIcon from "./FileIcon.vue";
import SegmentBar from "./SegmentBar.vue";

const props = defineProps<{ download: Download }>();
const emit = defineEmits<{ remove: [] }>();
const { percent, status, size, speed, timeLeft, notResumable } = useDownload(() => props.download);
const problem = computed(() => {
  if (props.download.error) return errorText(props.download.error);
  return notResumable.value ? t.value.notResumable : "";
});
</script>

<template>
  <tr>
    <td>
      <div class="name">
        <FileIcon :download="download" />
        <DownloadName :download="download" />
      </div>
      <small v-if="problem" :class="{ error: download.error }" :title="problem">{{ problem }}</small>
    </td>
    <td>
      <div class="meta">
        <span class="status" :class="download.status">{{ status }}</span>
        <span v-if="download.status !== 'completed'" class="end">{{ percent }}</span>
      </div>
      <SegmentBar v-if="download.status !== 'completed'" :download="download" />
    </td>
    <td class="number">{{ size }}</td>
    <td class="number wide">{{ speed }}</td>
    <td class="number wide">{{ timeLeft }}</td>
    <td class="number wider">{{ dateTime(download.createdAt) }}</td>
    <td><DownloadActions :download="download" @remove="emit('remove')" /></td>
  </tr>
</template>
