<script setup lang="ts">
import { reactive, ref } from "vue";
import { api, type Failure, type Settings } from "../api";
import { errorText, t } from "../i18n";
import { toFailure } from "../store";
import FolderField from "./FolderField.vue";
import ModalDialog from "./ModalDialog.vue";

const props = defineProps<{ settings: Settings }>();
const emit = defineEmits<{ close: [] }>();
const form = reactive({ url: "", fileName: "", dir: props.settings.dir, connections: props.settings.connections });
const error = ref<Failure>();
const busy = ref(false);

async function submit() {
  busy.value = true;
  try {
    await api.add({ ...form });
    emit("close");
  } catch (e) {
    error.value = toFailure(e);
  } finally {
    busy.value = false;
  }
}
</script>

<template>
  <ModalDialog :title="t.addDownload" @close="emit('close')" @submit="submit">
    <label>URL <input v-model="form.url" type="url" required autofocus placeholder="https://" spellcheck="false" /></label>
    <label>{{ t.fileName }} <input v-model="form.fileName" :placeholder="t.fileNameHint" spellcheck="false" /></label>
    <FolderField v-model="form.dir" />
    <label>{{ t.connections }} <input v-model.number="form.connections" type="number" min="1" max="32" required /></label>
    <p v-if="error" class="error" role="alert">{{ errorText(error) }}</p>
    <template #action><button class="primary" :disabled="busy">{{ t.download }}</button></template>
  </ModalDialog>
</template>
