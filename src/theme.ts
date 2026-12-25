import { getCurrentWindow } from "@tauri-apps/api/window";
import { ref, watchEffect } from "vue";

export const themes = ["system", "light", "dark"] as const;
export type Theme = (typeof themes)[number];

// Di localStorage, bukan di database: harus sudah diketahui sebelum halaman pertama kali digambar.
const KEY = "theme";
const saved = localStorage.getItem(KEY);
export const theme = ref<Theme>(themes.find((name) => name === saved) ?? "system");

watchEffect(() => {
  localStorage.setItem(KEY, theme.value);
  document.documentElement.dataset.theme = theme.value;
  // Bilah judul dan dialog sistem; isi halaman tetap benar walau ini gagal.
  getCurrentWindow().setTheme(theme.value === "system" ? null : theme.value).catch(console.error);
});
