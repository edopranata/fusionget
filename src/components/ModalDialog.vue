<script setup lang="ts">
import { onMounted, ref } from "vue";
import { t } from "../i18n";

defineProps<{ title: string }>();
const emit = defineEmits<{ close: []; submit: [] }>();
const dialog = ref<HTMLDialogElement>();
onMounted(() => dialog.value?.showModal());
</script>

<template>
  <dialog ref="dialog" :aria-label="title" @close="emit('close')">
    <form @submit.prevent="emit('submit')">
      <h2>{{ title }}</h2>
      <slot />
      <footer>
        <button type="button" @click="emit('close')">{{ t.cancel }}</button>
        <slot name="action" />
      </footer>
    </form>
  </dialog>
</template>
