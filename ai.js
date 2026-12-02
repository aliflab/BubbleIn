// Bridge for the AI chat (see src/ai.rs): one POST, answered as JSON text { status, text }.
// Network failures (offline, or a provider that blocks browser requests) reject with a readable message.
window.bubbleinFetch = async (url, headers, body) => {
  let res;
  try {
    res = await fetch(url, { method: "POST", headers: JSON.parse(headers), body });
  } catch (e) {
    throw new Error(`Could not reach ${new URL(url).host}. You may be offline, or this provider blocks requests from browsers.`);
  }
  return JSON.stringify({ status: res.status, text: await res.text() });
};
