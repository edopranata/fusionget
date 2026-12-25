<script setup lang="ts">
import { Maximize2, Pause, Play, X } from "@lucide/vue";
import { computed, onMounted, ref } from "vue";
import { api, type Status } from "./api";
import MiniRow from "./components/MiniRow.vue";
import { bytes } from "./format";
import { errorText, t } from "./i18n";
import { start } from "./start";
import { attempt, failure, sorted, totalSpeed } from "./store";

const order: Status[] = ["downloading", "queued", "paused", "failed"];
const unfinished = computed(() =>
  sorted.value.filter((d) => d.status !== "completed").sort((a, b) => order.indexOf(a.status) - order.indexOf(b.status)),
);
const loading = ref(true);

onMounted(() =>
  attempt(async () => {
    await start(() => {});
    loading.value = false;
  }),
);
</script>

<template>
  <main>
    <header>
      <span class="total">{{ t.speed(bytes(totalSpeed)) }}</span>
      <button class="icon" :aria-label="t.pauseAll" :title="t.pauseAll" @click="attempt(api.pauseAll)"><Pause /></button>
      <button class="icon" :aria-label="t.resumeAll" :title="t.resumeAll" @click="attempt(api.resumeAll)"><Play /></button>
      <button class="icon" :aria-label="t.leaveMini" :title="t.leaveMini" @click="attempt(api.closeMini)"><Maximize2 /></button>
    </header>
    <p v-if="failure" class="error banner" role="alert">
      {{ errorText(failure) }} <button class="icon" :aria-label="t.dismiss" :title="t.dismiss" @click="failure = undefined"><X /></button>
    </p>
    <ul v-if="unfinished.length">
      <MiniRow v-for="d in unfinished" :key="d.id" :download="d" />
    </ul>
    <p v-else-if="!loading" class="empty">{{ t.emptyMini }}</p>
  </main>
</template>
