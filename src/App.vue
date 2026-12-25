<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import { api, type Download, type Settings, type Status } from "./api";
import AddDialog from "./components/AddDialog.vue";
import DownloadRow from "./components/DownloadRow.vue";
import RemoveDialog from "./components/RemoveDialog.vue";
import SettingsDialog from "./components/SettingsDialog.vue";
import UpdateBanner from "./components/UpdateBanner.vue";
import { bytes, statusLabel } from "./format";
import { attempt, connect, message, sorted, totalSpeed } from "./store";

type Filter = Status | "all";
const filters: Filter[] = ["all", "downloading", "queued", "paused", "completed", "failed"];
const filter = ref<Filter>("all");
const settings = ref<Settings>();
const open = ref<"add" | "settings">();
const removing = ref<Download>();

const visible = computed(() => sorted.value.filter((d) => filter.value === "all" || d.status === filter.value));
const count = (f: Filter) => (f === "all" ? sorted.value.length : sorted.value.filter((d) => d.status === f).length);

function saved(value: Settings) {
  settings.value = value;
  open.value = undefined;
}

onMounted(() =>
  attempt(async () => {
    settings.value = await api.settings();
    await connect();
  }),
);
</script>

<template>
  <nav aria-label="Filter unduhan">
    <h1>FusionGet</h1>
    <button v-for="f in filters" :key="f" :class="{ selected: filter === f }" :aria-pressed="filter === f" @click="filter = f">
      <span>{{ f === "all" ? "Semua" : statusLabel[f] }}</span>
      <span class="count">{{ count(f) }}</span>
    </button>
    <button class="bottom" :disabled="!settings" @click="open = 'settings'">Pengaturan</button>
  </nav>

  <main>
    <header>
      <button class="primary" :disabled="!settings" @click="open = 'add'">Tambah unduhan</button>
      <button @click="attempt(api.pauseAll)">Jeda semua</button>
      <button @click="attempt(api.resumeAll)">Lanjutkan semua</button>
      <span class="speed">{{ bytes(totalSpeed) }}/dtk</span>
    </header>
    <UpdateBanner />
    <p v-if="message" class="error banner" role="alert">
      {{ message }} <button @click="message = ''">Tutup</button>
    </p>
    <ul v-if="visible.length">
      <DownloadRow v-for="d in visible" :key="d.id" :download="d" @remove="removing = d" />
    </ul>
    <div v-else class="empty">
      <p>{{ filter === "all" ? "Belum ada unduhan. Tambahkan URL untuk memulai." : "Tidak ada unduhan di sini." }}</p>
    </div>
  </main>

  <AddDialog v-if="open === 'add' && settings" :settings="settings" @close="open = undefined" />
  <SettingsDialog v-if="open === 'settings' && settings" :settings="settings" @close="open = undefined" @saved="saved" />
  <RemoveDialog v-if="removing" :download="removing" @close="removing = undefined" />
</template>
