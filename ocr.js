// Bridge between BubbleIn (Rust/wasm) and Tesseract.js, which index.html loads from a CDN.
// Returns JSON: { thumb: "data:image/jpeg;...", paras: [{ text, confidence, lines: [{ text, confidence }] }] }
let worker = null; // one Tesseract worker, created on first use and reused

window.bubbleinOcr = async function (file) {
  if (!window.Tesseract) throw new Error("The OCR engine did not load (are you offline?)");
  const bitmap = await createImageBitmap(file);
  const scale = Math.min(1, 220 / Math.max(bitmap.width, bitmap.height));
  const canvas = document.createElement("canvas");
  canvas.width = Math.max(1, Math.round(bitmap.width * scale));
  canvas.height = Math.max(1, Math.round(bitmap.height * scale));
  canvas.getContext("2d").drawImage(bitmap, 0, 0, canvas.width, canvas.height);
  const thumb = canvas.toDataURL("image/jpeg", 0.8);
  bitmap.close();

  worker ??= Tesseract.createWorker("eng").catch((e) => { worker = null; throw e; });
  const { data } = await (await worker).recognize(file, {}, { blocks: true });
  const paras = (data.blocks || []).flatMap((b) => b.paragraphs || []).map((p) => ({
    text: p.text,
    confidence: p.confidence,
    lines: (p.lines || []).map((l) => ({ text: l.text, confidence: l.confidence })),
  }));
  return JSON.stringify({ thumb, paras });
};
