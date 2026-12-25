import { mediaIn } from "./media.js";
import { ask, withSession } from "./native.js";
import { hostOf, loadSettings, saveSettings } from "./settings.js";

const $ = (id) => document.getElementById(id);
const text = chrome.i18n.getMessage;
document.documentElement.lang = chrome.i18n.getUILanguage();
document.querySelectorAll("[data-text]").forEach((el) => (el.textContent = text(el.dataset.text)));

const settings = await loadSettings();
const [tab] = await chrome.tabs.query({ active: true, currentWindow: true });
const host = hostOf(tab?.url);

$("enabled").checked = settings.enabled;
$("enabled").onchange = () => saveSettings({ enabled: $("enabled").checked });

$("minSizeMb").value = settings.minSizeMb;
$("minSizeMb").onchange = () => {
  if ($("minSizeMb").reportValidity()) saveSettings({ minSizeMb: Number($("minSizeMb").value) });
};

$("site").hidden = !host;
$("site").style.display = host ? "" : "none";
$("site").firstElementChild.textContent = text("site", host);
$("include").checked = !settings.excludedHosts.includes(host);
$("include").onchange = async () => {
  const others = (await loadSettings()).excludedHosts.filter((h) => h !== host);
  saveSettings({ excludedHosts: $("include").checked ? others : [...others, host] });
};

if (settings.lastError) {
  $("error").textContent = text("lastError", settings.lastError);
  chrome.action.setBadgeText({ text: "" });
}

const extensions = { "video/mp4": "mp4", "video/webm": "webm", "audio/mpeg": "mp3", "audio/mp4": "m4a", "audio/webm": "webm" };

function requestFor(item, height) {
  const title = tab.title?.trim() || host;
  if (item.kind !== "file") return { ...item, height, fileName: title };
  const fromUrl = new URL(item.url).pathname.match(/\.(\w{2,4})$/)?.[1];
  const extension = extensions[item.mime] ?? fromUrl;
  return { ...item, fileName: extension ? `${title}.${extension}` : title };
}

function clock(seconds) {
  const [h, m, s] = [seconds / 3600, (seconds / 60) % 60, seconds % 60].map((n) => String(Math.floor(n)).padStart(2, "0"));
  return h === "00" ? `${m}:${s}` : `${h}:${m}:${s}`;
}

function render(item) {
  const row = document.createElement("li");
  const name = document.createElement("p");
  const details = document.createElement("small");
  const choices = document.createElement("div");
  choices.className = "choices";
  name.textContent = new URL(item.url).pathname.split("/").pop() || hostOf(item.url);
  const size = item.size ? `${(item.size / 1048576).toFixed(1)} MB` : item.kind.toUpperCase();
  details.textContent = `${hostOf(item.url)} · ${size}`;

  const offer = (heights) => {
    const buttons = (heights.length ? heights : [undefined]).map((height) => {
      const button = document.createElement("button");
      button.textContent = height ? `${height}p` : text("best");
      button.onclick = async () => {
        choices.querySelectorAll("button").forEach((b) => (b.disabled = true));
        const sent = await chrome.runtime.sendMessage({ type: "download", request: requestFor(item, height) });
        const { lastError } = await loadSettings();
        choices.replaceChildren(Object.assign(document.createElement("span"), {
          textContent: sent ? text("sent") : lastError,
          className: sent ? "" : "bad",
        }));
      };
      return button;
    });
    choices.replaceChildren(...buttons);
  };
  offer([]);
  row.append(name, details, choices);
  $("items").append(row);
  return { item, row, details, offer };
}

/** Menampilkan durasi dan kualitas, serta menyembunyikan playlist turunan. */
async function inspect(entries) {
  await Promise.all(
    entries.filter(({ item }) => item.kind !== "file").map(async ({ item, details, offer }) => {
      try {
        const { media } = await ask({ type: "inspect", ...(await withSession(item)) });
        if (media.duration) details.textContent += ` · ${clock(media.duration)}`;
        offer(media.heights);
        for (const child of entries) if (media.children.includes(child.item.url)) child.row.hidden = true;
      } catch (error) {
        details.textContent += ` · ${error.message}`;
      }
    }),
  );
}

const entries = tab ? (await mediaIn(tab.id)).map(render) : [];
$("media").hidden = !entries.length;

try {
  const reply = await chrome.runtime.sendNativeMessage("com.fusionget.host", { type: "ping" });
  $("hint").hidden = reply.ok || !entries.some(({ item }) => item.kind !== "file");
  if (reply.ok) inspect(entries);
  $("status").textContent = reply.ok ? text("connected", reply.version) : text("closed");
} catch {
  $("status").textContent = text("missing");
  $("status").className = "bad";
}
