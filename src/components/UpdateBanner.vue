<script setup lang="ts">
import { onMounted, ref } from "vue";
import { api } from "../api";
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
    <span v-if="installing">Memasang FusionGet {{ version }}. Aplikasi akan terbuka kembali sendiri.</span>
    <span v-else>FusionGet {{ version }} tersedia.</span>
    <button :disabled="installing" @click="install">Perbarui sekarang</button>
  </p>
</template>
