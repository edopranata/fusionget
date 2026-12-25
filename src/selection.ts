import { computed, ref } from "vue";
import { downloads } from "./store";

const selectedId = ref<number>();
/** Unduhan yang sedang dibuka di panel detail. */
export const selected = computed(() => (selectedId.value === undefined ? undefined : downloads.get(selectedId.value)));
export const isSelected = (id: number) => selected.value?.id === id;

export function toggle(id: number) {
  selectedId.value = isSelected(id) ? undefined : id;
}
export function close() {
  selectedId.value = undefined;
}
