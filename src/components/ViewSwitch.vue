<script setup lang="ts">
import { LayoutGrid, List, Table2 } from "@lucide/vue";
import { t } from "../i18n";
import { view, views } from "../view";

const icons = { list: List, table: Table2, cards: LayoutGrid };
</script>

<template>
  <div class="switch" role="group" :aria-label="t.view">
    <button
      v-for="v in views"
      :key="v"
      class="icon"
      :class="{ selected: view === v }"
      :aria-pressed="view === v"
      :aria-label="t.views[v]"
      :title="t.views[v]"
      @click="view = v"
    >
      <component :is="icons[v]" />
    </button>
  </div>
</template>
