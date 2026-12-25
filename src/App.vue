<script setup lang="ts">
import { CircleAlert, CircleCheck, CirclePause, Clock, Download as DownloadIcon, Inbox, Pause, PictureInPicture2, Play, Plus, Settings2, X } from "@lucide/vue";
import { computed, onMounted, ref } from "vue";
import { api, type Download, type Settings, type Status } from "./api";
import AddDialog from "./components/AddDialog.vue";
import DetailPanel from "./components/DetailPanel.vue";
import DownloadCard from "./components/DownloadCard.vue";
import DownloadRow from "./components/DownloadRow.vue";
import DownloadTable from "./components/DownloadTable.vue";
import RemoveDialog from "./components/RemoveDialog.vue";
import SettingsDialog from "./components/SettingsDialog.vue";
import UpdateBanner from "./components/UpdateBanner.vue";
import ViewSwitch from "./components/ViewSwitch.vue";
import { bytes } from "./format";
import { errorText, language, t } from "./i18n";
import { isSelected, selected, toggle } from "./selection";
import { start } from "./start";
import { attempt, failure, sorted, totalSpeed } from "./store";
import { view } from "./view";

type Filter = Status | "all";
const filters: Filter[] = ["all", "downloading", "queued", "paused", "completed", "failed"];
const icons = {
  all: Inbox,
  downloading: DownloadIcon,
  queued: Clock,
  paused: CirclePause,
  completed: CircleCheck,
  failed: CircleAlert,
};
const filter = ref<Filter>("all");
const settings = ref<Settings>();
const open = ref<"add" | "settings">();
const removing = ref<Download>();
/** Mencegah pesan "belum ada unduhan" tampil sekilas sebelum daftar dimuat. */
const loading = ref(true);

const visible = computed(() => sorted.value.filter((d) => filter.value === "all" || d.status === filter.value));
const count = (f: Filter) => (f === "all" ? sorted.value.length : sorted.value.filter((d) => d.status === f).length);

function saved(value: Settings) {
  settings.value = value;
  language.value = value.language;
  open.value = undefined;
}

onMounted(() =>
  attempt(async () => {
    await start((loaded) => (settings.value = loaded));
    loading.value = false;
  }),
);
</script>

<template>
  <nav :aria-label="t.filterLabel">
    <h1>FusionGet</h1>
    <button v-for="f in filters" :key="f" :class="{ selected: filter === f }" :aria-pressed="filter === f" @click="filter = f">
      <component :is="icons[f]" />
      <span>{{ f === "all" ? t.all : t.status[f] }}</span>
      <span class="count">{{ count(f) }}</span>
    </button>
    <button class="bottom" :disabled="!settings" @click="open = 'settings'"><Settings2 /> {{ t.settings }}</button>
  </nav>

  <main>
    <header>
      <button class="primary" :disabled="!settings" @click="open = 'add'"><Plus /> {{ t.addDownload }}</button>
      <button :aria-label="t.pauseAll" :title="t.pauseAll" @click="attempt(api.pauseAll)"><Pause /> <span class="label">{{ t.pauseAll }}</span></button>
      <button :aria-label="t.resumeAll" :title="t.resumeAll" @click="attempt(api.resumeAll)"><Play /> <span class="label">{{ t.resumeAll }}</span></button>
      <span class="speed">{{ t.speed(bytes(totalSpeed)) }}</span>
      <ViewSwitch />
      <button class="icon" :aria-label="t.miniMode" :title="t.miniMode" @click="attempt(api.openMini)"><PictureInPicture2 /></button>
    </header>
    <UpdateBanner />
    <p v-if="failure" class="error banner" role="alert">
      {{ errorText(failure) }} <button class="icon" :aria-label="t.dismiss" :title="t.dismiss" @click="failure = undefined"><X /></button>
    </p>
    <DownloadTable v-if="visible.length && view === 'table'" :downloads="visible" @remove="removing = $event" />
    <ul v-else-if="visible.length" :class="view">
      <component
        :is="view === 'cards' ? DownloadCard : DownloadRow"
        v-for="d in visible"
        :key="d.id"
        :download="d"
        :class="{ selected: isSelected(d.id) }"
        @click="toggle(d.id)"
        @remove="removing = d"
      />
    </ul>
    <div v-else-if="!loading" class="empty">
      <Inbox />
      <p>{{ filter === "all" ? t.emptyAll : t.emptyFilter }}</p>
    </div>
    <DetailPanel v-if="selected" :download="selected" @remove="removing = selected" />
  </main>

  <AddDialog v-if="open === 'add' && settings" :settings="settings" @close="open = undefined" />
  <SettingsDialog v-if="open === 'settings' && settings" :settings="settings" @close="open = undefined" @saved="saved" />
  <RemoveDialog v-if="removing" :download="removing" @close="removing = undefined" />
</template>
