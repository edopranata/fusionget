<script setup lang="ts">
import type { Download } from "../api";
import { isSelected } from "../selection";

defineProps<{ download: Download }>();
</script>

<template>
  <!-- Tanpa handler: kliknya naik ke baris. Tombol ini membuat detail bisa dibuka lewat keyboard. -->
  <button class="name-button" :title="download.fileName" :aria-expanded="isSelected(download.id)">{{ download.fileName }}</button>
</template>
