import { hostOf, loadSettings, saveSettings } from "./settings.js";

const HOST = "com.fusionget.host";
// Sedikit lebih lama dari batas waktu di fusionget-host (8 dtk membuka + 12 dtk menjawab).
const REPLY_TIMEOUT = 22_000;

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

async function send(message) {
  const timeout = new Promise((_, reject) => setTimeout(() => reject(new Error("Timeout")), REPLY_TIMEOUT));
  const reply = await Promise.race([chrome.runtime.sendNativeMessage(HOST, message), timeout]);
  if (!reply?.ok) throw new Error(reply?.error ?? "Unknown error");
  return reply;
}

/** Menyerahkan unduhan ke FusionGet; `false` berarti browser harus mengunduhnya sendiri. */
async function handOver(request) {
  try {
    const cookies = await chrome.cookies.getAll({ url: request.url });
    await send({
      type: "add",
      userAgent: navigator.userAgent,
      cookies: cookies.map((c) => (c.name ? `${c.name}=${c.value}` : c.value)).join("; "),
      ...request,
    });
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
