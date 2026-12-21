// Bridge between BubbleIn (Rust/wasm) and Tesseract.js, which index.html loads from a CDN.
// Returns JSON: { thumb, paras: [{ lines: [{ text, confidence }] }], sparse: [{ text, confidence }] }
let worker = null; // one Tesseract worker, created on first use and reused

// Draws the image onto a white canvas so `maxSide` is its longest side (transparent PNGs become readable).
function draw(bitmap, maxSide, allowUpscale) {
  let scale = maxSide / Math.max(bitmap.width, bitmap.height);
  if (!allowUpscale) scale = Math.min(1, scale);
  const c = document.createElement("canvas");
  c.width = Math.max(1, Math.round(bitmap.width * scale));
  c.height = Math.max(1, Math.round(bitmap.height * scale));
  const g = c.getContext("2d");
  g.fillStyle = "#fff";
  g.fillRect(0, 0, c.width, c.height);
  g.imageSmoothingQuality = "high";
  g.drawImage(bitmap, 0, 0, c.width, c.height);
  return c;
}

const lineOf = (l) => ({ text: l.text, confidence: l.confidence });

window.bubbleinOcr = async function (file) {
  if (!window.Tesseract) throw new Error("The OCR engine did not load (are you offline?)");
  const bitmap = await createImageBitmap(file);
  const thumb = draw(bitmap, 220, false).toDataURL("image/jpeg", 0.8);
  // Tesseract misses small text; upscale small images (up to 3x) so text is large enough.
  const longest = Math.max(bitmap.width, bitmap.height);
  const page = draw(bitmap, Math.min(Math.max(longest, 2000), longest * 3), true);
  bitmap.close();

  worker ??= Tesseract.createWorker("eng").catch((e) => { worker = null; throw e; });
  const w = await worker;

  // Pass 1: automatic layout, which keeps paragraphs and lists together.
  await w.setParameters({ tessedit_pageseg_mode: Tesseract.PSM.AUTO });
  const auto = (await w.recognize(page, {}, { blocks: true })).data;
  const paras = (auto.blocks || []).flatMap((b) => b.paragraphs || []).map((p) => ({ lines: (p.lines || []).map(lineOf) }));

  // Pass 2: sparse text, which finds labels scattered around screenshots and diagrams.
  await w.setParameters({ tessedit_pageseg_mode: Tesseract.PSM.SPARSE_TEXT });
  const sparse = (await w.recognize(page, {}, { blocks: true })).data;
  const sparseLines = (sparse.blocks || []).flatMap((b) => b.paragraphs || []).flatMap((p) => p.lines || []).map(lineOf);

  return JSON.stringify({ thumb, paras, sparse: sparseLines });
};

// Drops this site's IndexedDB databases (Tesseract caches its language data there).
window.bubbleinClearCache = async function () {
  if (!indexedDB.databases) return;
  for (const d of await indexedDB.databases()) {
    await new Promise((done) => {
      const q = indexedDB.deleteDatabase(d.name);
      q.onsuccess = q.onerror = q.onblocked = done; // blocked: finishes once the page reloads
    });
  }
};
