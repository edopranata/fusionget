<script lang="ts">
import { ref } from "vue";

type Key = "name" | "progress" | "size" | "added";
// Di luar komponen, agar urutan bertahan saat berganti tampilan atau filter.
const sort = ref<{ key: Key; descending: boolean }>({ key: "added", descending: true });
</script>

<script setup lang="ts">
import { ArrowDown, ArrowUp } from "@lucide/vue";
import { computed } from "vue";
import type { Download } from "../api";
import { t } from "../i18n";
import { isSelected, toggle } from "../selection";
import { percentOf } from "../useDownload";
import DownloadTableRow from "./DownloadTableRow.vue";

const props = defineProps<{ downloads: Download[] }>();
const emit = defineEmits<{ remove: [download: Download] }>();

const columns: { id: "name" | "progress" | "size" | "speed" | "timeLeft" | "added"; key?: Key; class?: string }[] = [
  { id: "name", key: "name" },
  { id: "progress", key: "progress" },
  { id: "size", key: "size", class: "number" },
  { id: "speed", class: "number wide" },
  { id: "timeLeft", class: "number wide" },
  { id: "added", key: "added", class: "number wider" },
];

const compare: Record<Key, (a: Download, b: Download) => number> = {
  name: (a, b) => a.fileName.localeCompare(b.fileName, t.value.locale, { numeric: true }),
  progress: (a, b) => (percentOf(a) ?? -1) - (percentOf(b) ?? -1),
  size: (a, b) => (a.total ?? a.downloaded) - (b.total ?? b.downloaded),
  added: (a, b) => a.id - b.id,
};
const rows = computed(() => {
  const { key, descending } = sort.value;
  const direction = descending ? -1 : 1;
  return [...props.downloads].sort((a, b) => direction * compare[key](a, b) || b.id - a.id);
});

function sortBy(key: Key) {
  const same = sort.value.key === key;
  sort.value = { key, descending: same ? !sort.value.descending : key !== "name" };
}
const direction = (key?: Key) => {
  if (!key || sort.value.key !== key) return undefined;
  return sort.value.descending ? "descending" : "ascending";
};
</script>

<template>
  <div class="scroll">
    <table>
      <thead>
        <tr>
          <th v-for="c in columns" :key="c.id" scope="col" :class="[c.id, c.class]" :aria-sort="direction(c.key)">
            <button v-if="c.key" @click="sortBy(c.key)">
              {{ t.columns[c.id] }}
              <component :is="sort.descending ? ArrowDown : ArrowUp" v-if="direction(c.key)" />
            </button>
            <template v-else>{{ t.columns[c.id] }}</template>
          </th>
          <th class="tools"><span class="hidden">{{ t.columns.actions }}</span></th>
        </tr>
      </thead>
      <tbody>
        <DownloadTableRow
          v-for="d in rows"
          :key="d.id"
          :download="d"
          :class="{ selected: isSelected(d.id) }"
          @click="toggle(d.id)"
          @remove="emit('remove', d)"
        />
      </tbody>
    </table>
  </div>
</template>
