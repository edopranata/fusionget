<script setup lang="ts">
import { reactive, ref } from "vue";
import { api, type Settings } from "../api";
import FolderField from "./FolderField.vue";
import ModalDialog from "./ModalDialog.vue";

const props = defineProps<{ settings: Settings }>();
const emit = defineEmits<{ close: []; saved: [settings: Settings] }>();
const form = reactive({ ...props.settings, limitKb: Math.round(props.settings.speedLimit / 1024) });
const error = ref("");

async function submit() {
  const { limitKb, ...rest } = form;
  const settings = { ...rest, speedLimit: limitKb * 1024 };
  try {
    await api.updateSettings(settings);
    emit("saved", settings);
  } catch (e) {
    error.value = String(e);
  }
}
</script>

<template>
  <ModalDialog title="Pengaturan" @close="emit('close')" @submit="submit">
    <FolderField v-model="form.dir" />
    <label>Koneksi per unduhan <input v-model.number="form.connections" type="number" min="1" max="32" required /></label>
    <label>Unduhan bersamaan <input v-model.number="form.maxActive" type="number" min="1" max="10" required /></label>
    <label>
      Batas kecepatan total (KB/dtk)
      <input v-model.number="form.limitKb" type="number" min="0" max="100000000" required />
      <small>Isi 0 untuk tanpa batas.</small>
    </label>
    <p v-if="error" class="error" role="alert">{{ error }}</p>
    <template #action><button class="primary">Simpan</button></template>
  </ModalDialog>
</template>
