const HOST = "com.fusionget.host";
// Sedikit lebih lama dari batas waktu di fusionget-host (8 dtk membuka + 12 dtk menjawab).
const REPLY_TIMEOUT = 22_000;

/** Terjemahan menurut kode; teks dari aplikasi hanya cadangan. */
function errorText(reply) {
  const translated = reply?.code && chrome.i18n.getMessage(`error_${reply.code}`, reply.detail ?? "");
  return translated || reply?.error || "Unknown error";
}

export async function ask(message) {
  const timeout = new Promise((_, reject) => setTimeout(() => reject(new Error(errorText({ code: "appTimeout" }))), REPLY_TIMEOUT));
  const reply = await Promise.race([chrome.runtime.sendNativeMessage(HOST, message), timeout]);
  if (!reply?.ok) throw new Error(errorText(reply));
  return reply;
}

/** Melengkapi permintaan dengan cookie dan user agent browser. */
export async function withSession(request) {
  const cookies = await chrome.cookies.getAll({ url: request.url });
  return {
    userAgent: navigator.userAgent,
    cookies: cookies.map((c) => (c.name ? `${c.name}=${c.value}` : c.value)).join("; "),
    ...request,
  };
}
