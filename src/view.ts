import { ref, watch } from "vue";

export const views = ["list", "table", "cards"] as const;
export type View = (typeof views)[number];

const KEY = "view";
const saved = localStorage.getItem(KEY);
export const view = ref<View>(views.find((v) => v === saved) ?? "list");
watch(view, (value) => localStorage.setItem(KEY, value));
