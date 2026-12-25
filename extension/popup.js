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

try {
  const reply = await chrome.runtime.sendNativeMessage("com.fusionget.host", { type: "ping" });
  $("status").textContent = reply.ok ? text("connected", reply.version) : text("closed");
} catch {
  $("status").textContent = text("missing");
  $("status").className = "bad";
}
