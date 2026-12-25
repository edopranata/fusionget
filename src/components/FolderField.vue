<script setup lang="ts">
import { open } from "@tauri-apps/plugin-dialog";
import { attempt } from "../store";

const dir = defineModel<string>({ required: true });
const pick = () =>
  attempt(async () => {
    const chosen = await open({ directory: true, defaultPath: dir.value });
    if (chosen) dir.value = chosen;
  });
</script>

<template>
  <label>
    Simpan di
    <span class="row">
      <input v-model="dir" required spellcheck="false" />
      <button type="button" @click="pick">Pilih…</button>
    </span>
  </label>
</template>
