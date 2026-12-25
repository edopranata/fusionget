import { mediaIn, watchMedia } from "./media.js";
import { ask, withSession } from "./native.js";
import { hostOf, loadSettings, saveSettings } from "./settings.js";

watchMedia();

/** URL yang terakhir diminta dengan POST; mengulangnya dengan GET memberi hasil lain. */
const posted = new Set();
chrome.webRequest.onBeforeRequest.addListener(
  ({ method, url }) => {
    if (method === "GET") {
      posted.delete(url);
      return;
    }
    posted.add(url);
    if (posted.size > 50) posted.delete(posted.values().next().value);
  },
  { urls: ["http://*/*", "https://*/*"], types: ["main_frame", "sub_frame"] },
);

/** Menyerahkan unduhan ke FusionGet; `false` berarti browser harus mengunduhnya sendiri. */
async function handOver(request) {
  try {
    await ask({ type: "add", ...(await withSession(request)) });
    await report("");
    return true;
  } catch (error) {
    await report(error.message);
    return false;
  }
}

async function report(error) {
  await saveSettings({ lastError: error });
  await chrome.action.setBadgeBackgroundColor({ color: error ? "#b3261e" : "#0b6e6e" });
  await chrome.action.setBadgeText({ text: error ? "!" : "✓" });
  if (!error) setTimeout(() => chrome.action.setBadgeText({ text: "" }), 3000);
}

async function shouldTakeOver(item) {
  const url = item.finalUrl || item.url;
  if (!hostOf(url) || item.byExtensionId || item.incognito || posted.has(url)) return false;
  const { enabled, minSizeMb, excludedHosts } = await loadSettings();
  const size = Math.max(item.fileSize, item.totalBytes);
  if (!enabled || (size >= 0 && size < minSizeMb * 1024 * 1024)) return false;
  return ![url, item.url, item.referrer].some((u) => excludedHosts.includes(hostOf(u)));
}

async function takeOver(item) {
  if (!(await shouldTakeOver(item))) return false;
  const size = Math.max(item.fileSize, item.totalBytes);
  const accepted = await handOver({
    url: item.finalUrl || item.url,
    fileName: item.filename.split(/[\\/]/).pop(),
    referrer: item.referrer || undefined,
    mime: item.mime || undefined,
    size: size > 0 ? size : undefined,
  });
  if (!accepted) return false;
  // Baru dibatalkan setelah FusionGet memastikan server melayaninya.
  await chrome.downloads.cancel(item.id);
  await chrome.downloads.erase({ id: item.id });
  return true;
}

chrome.downloads.onDeterminingFilename.addListener((item, suggest) => {
  takeOver(item)
    .catch((error) => {
      console.error(error);
      return false;
    })
    .then((taken) => {
      if (!taken) suggest();
    });
  return true; // `suggest` dipanggil belakangan
});

chrome.runtime.onInstalled.addListener(async () => {
  await chrome.contextMenus.removeAll();
  const targetUrlPatterns = ["http://*/*", "https://*/*"];
  chrome.contextMenus.create({
    id: "link", contexts: ["link"], targetUrlPatterns, title: chrome.i18n.getMessage("menuLink"),
  });
  chrome.contextMenus.create({
    id: "media", contexts: ["video", "audio", "image"], targetUrlPatterns, title: chrome.i18n.getMessage("menuMedia"),
  });
});

chrome.contextMenus.onClicked.addListener(({ menuItemId, linkUrl, srcUrl, mediaType, frameUrl, pageUrl }) => {
  const url = menuItemId === "link" ? linkUrl : srcUrl;
  // Tautan bebas boleh berupa halaman HTML; media tidak.
  const mime = menuItemId === "link" ? "text/html" : `${mediaType}/*`;
  handOver({ url, mime, referrer: frameUrl || pageUrl });
});

/** Pesan dari popup dan tombol di atas video. */
const actions = {
  download: ({ request }) => handOver(request),
  hasMedia: async (_, { tab }) => (await mediaIn(tab.id)).length > 0,
  openPopup: (_, { tab }) => chrome.action.openPopup({ windowId: tab.windowId }),
};
chrome.runtime.onMessage.addListener((message, sender, respond) => {
  const action = Object.hasOwn(actions, message.type) && actions[message.type];
  if (!action) return false;
  Promise.resolve(action(message, sender)).then(respond, () => respond(false));
  return true;
});
