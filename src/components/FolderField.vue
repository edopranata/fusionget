<script setup lang="ts">
import { FolderOpen } from "@lucide/vue";
import { open } from "@tauri-apps/plugin-dialog";
import { t } from "../i18n";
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
    {{ t.saveIn }}
    <span class="row">
      <input v-model="dir" required spellcheck="false" />
      <button type="button" @click="pick"><FolderOpen /> {{ t.choose }}</button>
    </span>
  </label>
</template>
