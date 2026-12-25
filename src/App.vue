<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import { api, type Download, type Settings, type Status } from "./api";
import AddDialog from "./components/AddDialog.vue";
import DownloadRow from "./components/DownloadRow.vue";
import RemoveDialog from "./components/RemoveDialog.vue";
import SettingsDialog from "./components/SettingsDialog.vue";
import UpdateBanner from "./components/UpdateBanner.vue";
import { bytes } from "./format";
import { errorText, language, systemLanguage, t } from "./i18n";
import { attempt, connect, failure, sorted, totalSpeed } from "./store";

type Filter = Status | "all";
const filters: Filter[] = ["all", "downloading", "queued", "paused", "completed", "failed"];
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
    const [loaded, system] = await Promise.all([api.settings(), api.systemLanguage()]);
    systemLanguage.value = system;
    language.value = loaded.language;
    settings.value = loaded;
    await connect();
    loading.value = false;
  }),
);
</script>

<template>
  <nav :aria-label="t.filterLabel">
    <h1>FusionGet</h1>
    <button v-for="f in filters" :key="f" :class="{ selected: filter === f }" :aria-pressed="filter === f" @click="filter = f">
      <span>{{ f === "all" ? t.all : t.status[f] }}</span>
      <span class="count">{{ count(f) }}</span>
    </button>
    <button class="bottom" :disabled="!settings" @click="open = 'settings'">{{ t.settings }}</button>
  </nav>

  <main>
    <header>
      <button class="primary" :disabled="!settings" @click="open = 'add'">{{ t.addDownload }}</button>
      <button @click="attempt(api.pauseAll)">{{ t.pauseAll }}</button>
      <button @click="attempt(api.resumeAll)">{{ t.resumeAll }}</button>
      <span class="speed">{{ t.speed(bytes(totalSpeed)) }}</span>
    </header>
    <UpdateBanner />
    <p v-if="failure" class="error banner" role="alert">
      {{ errorText(failure) }} <button @click="failure = undefined">{{ t.dismiss }}</button>
    </p>
    <ul v-if="visible.length">
      <DownloadRow v-for="d in visible" :key="d.id" :download="d" @remove="removing = d" />
    </ul>
    <div v-else-if="!loading" class="empty">
      <p>{{ filter === "all" ? t.emptyAll : t.emptyFilter }}</p>
    </div>
  </main>

  <AddDialog v-if="open === 'add' && settings" :settings="settings" @close="open = undefined" />
  <SettingsDialog v-if="open === 'settings' && settings" :settings="settings" @close="open = undefined" @saved="saved" />
  <RemoveDialog v-if="removing" :download="removing" @close="removing = undefined" />
</template>
