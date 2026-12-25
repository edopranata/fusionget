const defaults = { enabled: true, minSizeMb: 1, excludedHosts: [], lastError: "" };

export const loadSettings = () => chrome.storage.local.get(defaults);
export const saveSettings = (changes) => chrome.storage.local.set(changes);

export function hostOf(url) {
  try {
    const { protocol, hostname } = new URL(url);
    return /^https?:$/.test(protocol) ? hostname : "";
  } catch {
    return "";
  }
}
