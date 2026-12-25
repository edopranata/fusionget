import { api, type Settings } from "./api";
import { language, systemLanguage } from "./i18n";
import { connect } from "./store";

/** Persiapan yang sama untuk jendela utama dan mode mini. */
export async function start(ready: (settings: Settings) => void) {
  const [settings, system] = await Promise.all([api.settings(), api.systemLanguage()]);
  systemLanguage.value = system;
  language.value = settings.language;
  ready(settings);
  await connect();
}
