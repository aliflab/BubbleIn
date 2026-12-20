// Share links: the board JSON, deflate-compressed and base64url-encoded, in the URL hash.
// shortcut: the whole board lives in the link, so boards with many images make links too long for some apps; upgrade to a file or a server if that bites.
async function pipe(bytes, stream) {
  return new Uint8Array(await new Response(new Blob([bytes]).stream().pipeThrough(stream)).arrayBuffer());
}

window.bubbleinPack = async function (json) {
  const bytes = await pipe(new TextEncoder().encode(json), new CompressionStream("deflate-raw"));
  let bin = "";
  for (let i = 0; i < bytes.length; i += 0x8000) bin += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  const data = btoa(bin).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
  return location.origin + location.pathname + "#share=" + data;
};

window.bubbleinUnpack = async function (data) {
  const bytes = Uint8Array.from(atob(data.replace(/-/g, "+").replace(/_/g, "/")), (c) => c.charCodeAt(0));
  return new TextDecoder().decode(await pipe(bytes, new DecompressionStream("deflate-raw")));
};
