<script setup lang="ts">
import { ref } from "vue";
import { api, type Download } from "../api";
import { attempt } from "../store";
import ModalDialog from "./ModalDialog.vue";

const props = defineProps<{ download: Download }>();
const emit = defineEmits<{ close: [] }>();
const deleteFile = ref(false);

async function submit() {
  await attempt(() => api.remove(props.download.id, deleteFile.value));
  emit("close");
}
</script>

<template>
  <ModalDialog title="Hapus unduhan?" @close="emit('close')" @submit="submit">
    <p class="break">{{ download.fileName }}</p>
    <label v-if="download.status === 'completed'" class="check">
      <input v-model="deleteFile" type="checkbox" /> Hapus juga filenya secara permanen
    </label>
    <p v-else>Data yang sudah terunduh sebagian akan ikut dihapus.</p>
    <template #action><button class="danger">Hapus</button></template>
  </ModalDialog>
</template>
