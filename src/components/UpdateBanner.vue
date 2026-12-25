<script setup lang="ts">
import { onMounted, ref } from "vue";
import { api } from "../api";
import { t } from "../i18n";
import { attempt } from "../store";

const version = ref("");
const installing = ref(false);

onMounted(async () => {
  try {
    version.value = (await api.checkUpdate())?.version ?? "";
  } catch {
    // Sedang offline; diperiksa lagi saat aplikasi dibuka berikutnya.
  }
});

async function install() {
  installing.value = true;
  await attempt(api.installUpdate);
  installing.value = false;
}
</script>

<template>
  <p v-if="version" class="banner" role="status">
    <span v-if="installing">{{ t.updateInstalling(version) }}</span>
    <span v-else>{{ t.updateAvailable(version) }}</span>
    <button :disabled="installing" @click="install">{{ t.updateNow }}</button>
  </p>
</template>
