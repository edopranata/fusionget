<script setup lang="ts">
import { ExternalLink, FolderOpen, Pause, Play, RefreshCw, RotateCcw, Trash2 } from "@lucide/vue";
import { computed } from "vue";
import { api, type Download } from "../api";
import { t } from "../i18n";
import { attempt } from "../store";

const props = defineProps<{ download: Download; /** Hanya aksi utamanya. */ compact?: boolean }>();
const emit = defineEmits<{ remove: [] }>();

const actions = computed(() => {
  const { id, status } = props.download;
  const run = (action: (id: number) => Promise<void>) => () => attempt(() => action(id));
  const remove = { icon: Trash2, label: t.value.remove, run: () => emit("remove") };
  switch (status) {
    case "completed":
      return [
        { icon: ExternalLink, label: t.value.open, run: run(api.open) },
        { icon: FolderOpen, label: t.value.showInFolder, run: run(api.reveal) },
        remove,
      ];
    case "paused":
      return [{ icon: Play, label: t.value.resume, run: run(api.resume) }, remove];
    case "failed":
      return [
        { icon: RefreshCw, label: t.value.retry, run: run(api.resume) },
        { icon: RotateCcw, label: t.value.startOver, run: run(api.restart) },
        remove,
      ];
    default:
      return [{ icon: Pause, label: t.value.pause, run: run(api.pause) }, remove];
  }
});
</script>

<template>
  <div class="actions" @click.stop>
    <button
      v-for="action in compact ? actions.slice(0, 1) : actions"
      :key="action.label"
      class="icon"
      :title="action.label"
      :aria-label="`${action.label}: ${download.fileName}`"
      @click="action.run"
    >
      <component :is="action.icon" />
    </button>
  </div>
</template>
