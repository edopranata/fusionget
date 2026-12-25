// Mengenali video dari respons jaringan tiap tab.
import { hostOf } from "./settings.js";

const MAX_ITEMS = 20;
const MIN_FILE = 1024 * 1024;
/** Di luar cakupan FusionGet; lihat blueprint. */
const IGNORED_HOSTS = ["youtube.com", "googlevideo.com"];

const keyOf = (tabId) => `tab${tabId}`;

export async function mediaIn(tabId) {
  const key = keyOf(tabId);
  return (await chrome.storage.session.get(key))[key] ?? [];
}

// Baca-ubah-tulis harus berurutan karena banyak respons datang bersamaan.
let queue = Promise.resolve();
const inOrder = (work) => (queue = queue.then(work).catch(console.error));

function classify({ type, url, responseHeaders }) {
  const header = (name) => responseHeaders.find((h) => h.name.toLowerCase() === name)?.value ?? "";
  const mime = header("content-type").split(";")[0].trim().toLowerCase();
  const path = new URL(url).pathname;
  if (/mpegurl/.test(mime) || /\.m3u8$/i.test(path)) return { kind: "hls" };
  if (mime === "application/dash+xml" || /\.mpd$/i.test(path)) return { kind: "dash" };
  // Potongan stream diminta lewat fetch/XHR; file utuh lewat elemen <video>/<audio>.
  if (type !== "media" || !/^(video|audio)\//.test(mime) || mime === "video/mp2t") return null;
  const size = Number(header("content-range").split("/")[1] || header("content-length"));
  return size >= MIN_FILE ? { kind: "file", mime, size } : null;
}

async function remember(tabId, item) {
  const items = await mediaIn(tabId);
  if (items.length >= MAX_ITEMS || items.some((known) => known.url === item.url)) return;
  items.push(item);
  await chrome.storage.session.set({ [keyOf(tabId)]: items });
  // Tab bisa saja sudah ditutup.
  await chrome.action.setBadgeText({ tabId, text: String(items.length) }).catch(() => {});
}

const isAttachment = ({ responseHeaders }) =>
  responseHeaders.some((h) => h.name.toLowerCase() === "content-disposition" && /^\s*attachment/i.test(h.value ?? ""));

export function watchMedia() {
  chrome.webRequest.onHeadersReceived.addListener(
    (details) => {
      const { tabId, type, url, statusCode, initiator = "" } = details;
      if (tabId < 0 || statusCode < 200 || statusCode >= 300) return;
      if (type === "main_frame") {
        // Halaman baru; unduhan tidak mengganti halaman.
        if (statusCode !== 204 && !isAttachment(details)) inOrder(() => chrome.storage.session.remove(keyOf(tabId)));
        return;
      }
      const hosts = [hostOf(url), hostOf(initiator)];
      if (hosts.some((host) => IGNORED_HOSTS.some((h) => host === h || host.endsWith(`.${h}`)))) return;
      const media = classify(details);
      const referrer = hostOf(initiator) ? `${initiator}/` : undefined;
      if (media) inOrder(() => remember(tabId, { url, referrer, ...media }));
    },
    { urls: ["http://*/*", "https://*/*"], types: ["main_frame", "media", "xmlhttprequest", "other"] },
    ["responseHeaders"],
  );
  chrome.tabs.onRemoved.addListener((tabId) => inOrder(() => chrome.storage.session.remove(keyOf(tabId))));
}
