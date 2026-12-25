import { computed, ref, watchEffect } from "vue";
import type { Failure, Language } from "../api";
import { en, type Messages } from "./en";
import { id } from "./id";

/** Setelan pengguna; `auto` mengikuti bahasa sistem. */
export const language = ref<Language>("auto");
export const systemLanguage = ref<Language>("en");

export const t = computed<Messages>(() => {
  const chosen = language.value === "auto" ? systemLanguage.value : language.value;
  return chosen === "id" ? id : en;
});

watchEffect(() => (document.documentElement.lang = t.value.locale));

export function errorText({ code, detail }: Failure): string {
  const errors: Partial<Record<string, (detail: string) => string>> = t.value.errors;
  return errors[code]?.(detail ?? "") ?? detail ?? code;
}
