<script setup lang="ts">
import { reactive, ref } from "vue";
import { api, type Settings } from "../api";
import FolderField from "./FolderField.vue";
import ModalDialog from "./ModalDialog.vue";

const props = defineProps<{ settings: Settings }>();
const emit = defineEmits<{ close: [] }>();
const form = reactive({ url: "", fileName: "", dir: props.settings.dir, connections: props.settings.connections });
const error = ref("");
const busy = ref(false);

async function submit() {
  busy.value = true;
  try {
    await api.add({ ...form });
    emit("close");
  } catch (e) {
    error.value = String(e);
  } finally {
    busy.value = false;
  }
}
</script>

<template>
  <ModalDialog title="Tambah unduhan" @close="emit('close')" @submit="submit">
    <label>URL <input v-model="form.url" type="url" required autofocus placeholder="https://" spellcheck="false" /></label>
    <label>Nama file <input v-model="form.fileName" placeholder="Otomatis dari server" spellcheck="false" /></label>
    <FolderField v-model="form.dir" />
    <label>Koneksi <input v-model.number="form.connections" type="number" min="1" max="32" required /></label>
    <p v-if="error" class="error" role="alert">{{ error }}</p>
    <template #action><button class="primary" :disabled="busy">Unduh</button></template>
  </ModalDialog>
</template>
