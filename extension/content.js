// Tombol kecil di sudut video. Muncul hanya bila tab ini punya video yang bisa diunduh.
{
  const MIN_WIDTH = 200;
  let button;
  let hideTimer;
  let checkedAt = 0;

  const create = () => {
    const host = document.createElement("div");
    host.style.cssText = "all:initial;position:fixed;z-index:2147483647";
    const root = host.attachShadow({ mode: "closed" });
    const element = document.createElement("button");
    element.textContent = chrome.i18n.getMessage("videoButton");
    element.style.cssText =
      "font:600 13px system-ui,sans-serif;padding:7px 12px;border:1px solid #ffffff80;border-radius:6px;" +
      "background:#0b5c5c;color:#fff;cursor:pointer";
    element.addEventListener("click", (event) => {
      event.preventDefault();
      event.stopPropagation();
      chrome.runtime.sendMessage({ type: "openPopup" }).catch(() => {});
    });
    root.append(element);
    return host;
  };

  const show = (video) => {
    button ??= create();
    const box = video.getBoundingClientRect();
    button.style.top = `${Math.max(8, box.top + 10)}px`;
    button.style.right = `${Math.max(8, document.documentElement.clientWidth - box.right + 10)}px`;
    if (!button.isConnected) document.documentElement.append(button);
    clearTimeout(hideTimer);
    hideTimer = setTimeout(() => button.remove(), 2500);
  };

  document.addEventListener(
    "pointermove",
    async ({ clientX, clientY }) => {
      if (Date.now() - checkedAt < 300) return;
      checkedAt = Date.now();
      // Pemutar video biasanya menutupi <video> dengan kontrolnya sendiri.
      const video = document.elementsFromPoint(clientX, clientY).find((el) => el instanceof HTMLVideoElement);
      if (!video || video.clientWidth < MIN_WIDTH) return;
      try {
        if (await chrome.runtime.sendMessage({ type: "hasMedia" })) show(video);
      } catch {
        // Ekstensi baru saja diperbarui; halaman perlu dimuat ulang.
      }
    },
    { passive: true, capture: true },
  );
}
