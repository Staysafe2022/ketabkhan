// pdf.js in its sandboxed frame (frame.html). The reader page sends a PDF's bytes and asks for a
// page's text with its positions, a page picture, or a grey picture for text recognition. Settings
// as GrapheneOS's PDF Viewer: no eval (isEvalSupported false), no XFA forms, no scripting, no
// WebAssembly (the JavaScript JPEG 2000 decoder instead), no system fonts (only pdf.js's own) and no font
// loading by the browser at all (disableFontFace: a PDF's fonts are read by pdf.js itself and drawn as shapes; the frame's
// policy has no font-src, so default-src 'none' refuses every font from anywhere),
// images capped; the document comes as bytes, never fetched.
import "./polyfill.js";
import * as pdfjsLib from "./pdf.mjs";

const BASE = new URL("./", import.meta.url).href;
// A sandboxed frame has no origin, and the browser refuses it a worker by address: pdf.js then worked in the page's own thread, and
// the whole page stood still while a picture was decoded (a second for a JPEG 2000 scan). A worker from the frame's own words is
// allowed. (On the Mac pdf.js has a web view with an origin.) «export»: what pdf.js looks for should the worker not start after all.
// worker.mjs loads polyfill.js before pdf.worker.mjs (as GrapheneOS PdfViewer's viewer/js/worker.js).
pdfjsLib.GlobalWorkerOptions.workerSrc = self.origin !== "null" ? BASE + "worker.mjs"
  : URL.createObjectURL(new Blob([`export * from ${JSON.stringify(BASE + "worker.mjs")};`], { type: "text/javascript" }));
// The reader page gives each PDF a number: here are the open one and, for a moment, the one being opened. (The open one stays until
// the new one is there: when that cannot be opened, the reader goes on with the book that is on the screen.)
const docs = new Map();
let currentState = null; // ({ doc, aborts, renders } for the present request)
let doc = null; // (the PDFDocumentProxy of the present request)
function abortState(pdf) {
  const old = docs.get(pdf);
  if (!old) return;
  for (const ac of old.aborts) ac.abort();
  old.aborts.clear();
  for (const rt of old.renders) { try { rt.cancel(); } catch (_) {} }
  old.renders.clear();
}
async function letGo(pdf) {
  abortState(pdf);
  const old = docs.get(pdf);
  docs.delete(pdf);
  if (!old) return;
  // (pdf.js 6: a document is closed through its loading task; the document itself has no destroy)
  await old.doc.loadingTask.destroy().catch(() => {});
}

const IMAGE_OPS = new Set([pdfjsLib.OPS.paintImageXObject, pdfjsLib.OPS.paintInlineImageXObject,
  pdfjsLib.OPS.paintImageMaskXObject, pdfjsLib.OPS.paintImageXObjectRepeat]);

// the password the reader page's dialog gives back (null: the dialog was closed)
let passwordWaiter = null;

const MAX_PDF_PAGES = 5000;
const MAX_ITEMS_PER_PAGE = 40000;
const MAX_OPS_FOR_RULES = 200000;
// A larger picture is left out, and its page looks empty. A newspaper page scanned at 400 dpi has 67 to 160 million pixels
// (a phone has less memory)
const MAX_IMAGE_PIXELS = (/Android|iPhone|iPad/.test(navigator.userAgent) ? 64 : 160) * 1024 * 1024;

// A page is drawn no larger than this many pixels (GrapheneOS PDF Viewer's MAX_RENDER_PIXELS: 8,388,608): a page that claims
// to be metres wide would otherwise ask for a canvas of billions of pixels.
const MAX_RENDER_PIXELS = 8_388_608;
const MAX_RENDER_DIM = 8192;
const MAX_VIEW_PIXELS = 4_000_000;
// A JPEG 2000 scan above this is read at a half or a quarter of its size, still more than a page is drawn with: a newspaper page of
// 158 million pixels took 21 seconds each time it was drawn.
const MAX_DECODED_PIXELS = 4 * MAX_RENDER_PIXELS;

async function open(bytes, requestId, pdf, keep) {
  for (const k of [...docs.keys()]) if (k !== keep) await letGo(k);
  const task = pdfjsLib.getDocument({
    data: new Uint8Array(bytes),
    isEvalSupported: false, enableXfa: false, enableScripting: false, enablePermissions: false,
    useWasm: false, useSystemFonts: false, disableFontFace: true, isImageDecoderSupported: false,
    disableRange: true, disableStream: true, disableAutoFetch: true, isOffscreenCanvasSupported: false,
    wasmUrl: BASE + "wasm/", standardFontDataUrl: BASE + "standard_fonts/", cMapUrl: BASE + "cmaps/", cMapPacked: true,
    maxImageSize: MAX_IMAGE_PIXELS, canvasMaxAreaInBytes: 4 * MAX_DECODED_PIXELS, stopAtErrors: false,
    verbosity: 0, // (errors only: pdf.js's warnings, which can name a PDF's fonts or contents, are not written to the console)
  });
  let cancelled = false;
  // An encrypted PDF asks for its password (again, when it was wrong): the reader page shows the dialog and answers with
  // {op: "password", value} or {op: "password", cancel: true}.
  task.onPassword = (update, reason) => {
    send({ needPassword: true, id: requestId, again: reason === pdfjsLib.PasswordResponses.INCORRECT_PASSWORD });
    new Promise(r => { passwordWaiter = r; }).then(value => {
      passwordWaiter = null;
      if (value == null) { cancelled = true; task.destroy().catch(() => {}); } else update(value);
    });
  };
  let next;
  try {
    next = await task.promise;
  } catch (err) {
    await task.destroy().catch(() => {});
    throw new Error(cancelled ? "password cancelled" : String((err && err.message) || err));
  }
  docs.set(pdf, { doc: next, aborts: new Set(), renders: new Set() });
  if (next.numPages > MAX_PDF_PAGES) {
    const tooMany = next.numPages;
    await letGo(pdf);
    throw new Error(`این PDF خیلی بزرگ است (${tooMany} صفحه؛ حداکثر ${MAX_PDF_PAGES} صفحه).`);
  }
  return { pages: next.numPages };
}

// a page's text: [text, x0, top, x1, bottom, size, rtl, end of line] per piece, in the page's
// coordinates (points, top left at 0,0); images: whether a page without text has pictures
async function text(n) {
  const page = await doc.getPage(n);
  // (the page's memory is let go even when reading it fails: a damaged page must not stay in memory)
  try { return await textOf(page); } finally { page.cleanup(); }
}
// Detects an isolated short horizontal footnote separator rule drawn in the lower half of a PDF page.
// Emitting a synthetic "─────" marker at its exact y-position lets the Rust extractor reliably skip
// Persian footnotes (پانویس/پاورقی) even when they use the same font size as body text.
function findFootnoteRules(ops, vp) {
  const OPS = pdfjsLib.OPS;
  if (!ops || !Array.isArray(ops.fnArray)) return [];
  const stack = [];
  let ctm = vp.transform.slice();
  const pt = (x, y) => [ctm[0] * x + ctm[2] * y + ctm[4], ctm[1] * x + ctm[3] * y + ctm[5]];
  const MAX_STACK = 128;
  const rules = [];
  const pushRule = r => {
    if (rules.length > 2) return;
    if (!rules.some(u => Math.abs(u.y - r.y) < 4)) rules.push(r);
  };
  const addSeg = (x1, y1, x2, y2) => {
    const [ax, ay] = pt(x1, y1), [bx, by] = pt(x2, y2);
    if (Math.abs(ay - by) > 2.5) return;
    const x0 = Math.min(ax, bx), xEnd = Math.max(ax, bx), y = (ay + by) * 0.5;
    const w = xEnd - x0;
    if (w >= vp.width * 0.08 && w <= vp.width * 0.68 && y >= vp.height * 0.42 && y <= vp.height * 0.94) {
      pushRule({ x0, x1: xEnd, y });
    }
  };
  const addRect = (x, y, w, h) => {
    const [ax, ay] = pt(x, y), [bx, by] = pt(x + w, y + h);
    const rx0 = Math.min(ax, bx), rx1 = Math.max(ax, bx);
    const ry0 = Math.min(ay, by), ry1 = Math.max(ay, by);
    const rw = rx1 - rx0, rh = ry1 - ry0;
    if (rh <= 3.5 && rw >= vp.width * 0.08 && rw <= vp.width * 0.68 && ry0 >= vp.height * 0.42 && ry1 <= vp.height * 0.94) {
      pushRule({ x0: rx0, x1: rx1, y: (ry0 + ry1) * 0.5 });
    }
  };
  for (let i = 0; i < ops.fnArray.length && rules.length <= 2; i++) {
    const fn = ops.fnArray[i], a = ops.argsArray[i];
    if (fn === OPS.save) {
      if (stack.length < MAX_STACK) stack.push(ctm.slice());
    } else if (fn === OPS.restore) {
      if (stack.length) ctm = stack.pop();
    } else if (fn === OPS.transform && a && a.length === 6) {
      ctm = pdfjsLib.Util.transform(ctm, a);
    } else if (fn === OPS.rectangle && a && a.length === 4) {
      addRect(a[0], a[1], a[2], a[3]);
    } else if (fn === OPS.constructPath && a) {
      // pdf.js 6.x packs constructPath as [paintOp, [Float32Array_path_ops_and_coords], minMax];
      // older pdf.js used [subOpsArray, coordsArray]. Handle both safely.
      if (Array.isArray(a[0]) && Array.isArray(a[1])) {
        const sub = a[0], coords = a[1];
        let cx = 0, cy = 0, ci = 0;
        for (let j = 0; j < sub.length && rules.length <= 2; j++) {
          const op = sub[j];
          if (op === OPS.moveTo) { cx = coords[ci++]; cy = coords[ci++]; }
          else if (op === OPS.lineTo) { const nx = coords[ci++], ny = coords[ci++]; addSeg(cx, cy, nx, ny); cx = nx; cy = ny; }
          else if (op === OPS.rectangle) { const rx = coords[ci++], ry = coords[ci++], rw = coords[ci++], rh = coords[ci++]; addRect(rx, ry, rw, rh); }
          else if (op === OPS.curveTo) { cx = coords[ci + 4]; cy = coords[ci + 5]; ci += 6; }
          else if (op === OPS.curveTo2 || op === OPS.curveTo3) { cx = coords[ci + 2]; cy = coords[ci + 3]; ci += 4; }
        }
      } else if (Array.isArray(a[1]) && a[1][0] && typeof a[1][0].length === "number") {
        const buf = a[1][0];
        let cx = 0, cy = 0, j = 0;
        while (j < buf.length && rules.length <= 2) {
          const op = buf[j++];
          if (op === 0 /* moveTo */) { cx = buf[j++]; cy = buf[j++]; }
          else if (op === 1 /* lineTo */) { const nx = buf[j++], ny = buf[j++]; addSeg(cx, cy, nx, ny); cx = nx; cy = ny; }
          else if (op === 2 /* curveTo */) { cx = buf[j + 4]; cy = buf[j + 5]; j += 6; }
          else if (op === 3 /* quadraticCurveTo */) { cx = buf[j + 2]; cy = buf[j + 3]; j += 4; }
          else if (op === 4 /* closePath */) { /* no args */ }
          else break;
        }
      }
    }
  }
  return rules.length >= 1 && rules.length <= 2 ? rules : [];
}

async function textOf(page) {
  const vp = page.getViewport({ scale: 1 });
  // (unnormalized: a «لا» ligature stays one character; pdf.js's own expansion came out reversed
  // after its right-to-left reordering, «پلاسچی» → «پالسچی»; the app's repair expands it)
  const reader = page.streamTextContent({ disableNormalization: true }).getReader();
  const items = [];
  let remaining = 2_000_000;
  let complete = false;
  try {
    for (;;) {
      const { value, done } = await reader.read();
      if (done) {
        complete = true;
        break;
      }
      for (const it of value.items) {
        if (typeof it.str === "string") {
          remaining -= it.str.length;
          if (remaining < 0) throw new Error("PDF page text exceeds the extraction limit");
        }
        if (typeof it.str === "string" && items.length >= MAX_ITEMS_PER_PAGE) throw new Error("PDF page has too many text items");
        if (typeof it.str !== "string") continue;
        const [a, b, c, d, e, f] = pdfjsLib.Util.transform(vp.transform, it.transform);
        const size = Math.hypot(c, d) || 1;
        if (!it.str.trim() && !it.hasEOL) continue;
        // Skip vertical/sideways margin or photo-credit runs so they never merge into horizontal body lines
        if (Math.abs(b) > Math.abs(a) * 1.5) continue;
        const x0 = Math.min(e, e + it.width), x1 = Math.max(e, e + it.width);
        const top = f - size * 0.8, bot = f + size * 0.2;
        // Skip off-page items outside the visible CropBox/viewport (e.g. facing page of a cropped spread)
        if (x1 <= 0.5 || x0 >= vp.width - 0.5 || bot <= 0.5 || top >= vp.height - 0.5) continue;
        items.push([it.str, x0, top, x1, bot, size, it.dir === "rtl" ? 1 : 0, it.hasEOL ? 1 : 0]);
      }
    }
  } finally {
    if (!complete) await reader.cancel().catch(() => {});
    reader.releaseLock();
  }
  let images = false;
  try {
    const ops = await page.getOperatorList();
    images = ops.fnArray.some(f => IMAGE_OPS.has(f));
    if (items.some(i => i[0].trim()) && ops.fnArray.length <= MAX_OPS_FOR_RULES) {
      for (const r of findFootnoteRules(ops, vp)) {
        const above = items.filter(i => i[0].trim() && i[4] < r.y - 1).length;
        const below = items.filter(i => i[0].trim() && i[2] > r.y + 1).length;
        if (above >= 4 && below >= 1) {
          items.push(["─────", r.x0, r.y, r.x1, r.y + 1, 8, 1, 1]);
        }
      }
    }
  } catch {}
  return { w: vp.width, h: vp.height, items, images };
}

async function draw(n, scale, maxPixels = MAX_RENDER_PIXELS) {
  const page = await doc.getPage(n);
  try { return await drawPage(page, scale, maxPixels); } finally { page.cleanup(); }
}
async function drawPage(page, scale, maxPixels = MAX_RENDER_PIXELS) {
  let vp = page.getViewport({ scale });
  const pixels = vp.width * vp.height;
  if (!(pixels > 0) || !Number.isFinite(pixels)) throw new Error("this page has no usable size");
  let clamp = 1;
  if (pixels > maxPixels) clamp = Math.min(clamp, Math.sqrt(maxPixels / pixels));
  const maxDim = Math.max(vp.width, vp.height);
  if (maxDim > MAX_RENDER_DIM) clamp = Math.min(clamp, MAX_RENDER_DIM / maxDim);
  if (clamp < 1) vp = page.getViewport({ scale: scale * clamp });
  const canvas = document.createElement("canvas");
  canvas.width = Math.max(1, Math.floor(vp.width)); canvas.height = Math.max(1, Math.floor(vp.height));
  const ctx = canvas.getContext("2d", { alpha: false });
  if (!ctx) throw new Error("canvas unavailable");
  ctx.fillStyle = "#fff"; ctx.fillRect(0, 0, canvas.width, canvas.height);
  // (intent "print": drawn at once, not frame by frame with requestAnimationFrame, which WebKit holds
  // back while the window is not in front: the picture never came)
  const renderTask = page.render({ canvasContext: ctx, viewport: vp, intent: "print" });
  const state = currentState;
  if (state) state.renders.add(renderTask);
  try {
    await renderTask.promise;
  } finally {
    if (state) state.renders.delete(renderTask);
  }
  return canvas;
}

// a page picture `width` pixels wide, as fast JPEG (5x-10x faster & smaller than PNG on mobile)
async function render(n, width) {
  const page = await doc.getPage(n);
  let canvas;
  try {
    const baseW = Math.max(1, page.getViewport({ scale: 1 }).width);
    const scale = Math.min(6, Math.max(0.1, width / baseW));
    canvas = await drawPage(page, scale, MAX_VIEW_PIXELS);
  } finally {
    page.cleanup();
  }
  try {
    const blob = await new Promise(r => canvas.toBlob(b => r(b), "image/jpeg", 0.86));
    if (blob) return blob;
    return await new Promise(r => canvas.toBlob(r, "image/png"));
  } finally {
    canvas.width = 0; canvas.height = 0;
  }
}

// grey pixels at `dpi`, for text recognition
async function gray(n, dpi) {
  const canvas = await draw(n, dpi / 72, MAX_RENDER_PIXELS);
  try {
    const { width: w, height: h } = canvas;
    const rgba = canvas.getContext("2d").getImageData(0, 0, w, h).data;
    const px = new Uint8Array(w * h);
    for (let i = 0, j = 0; i < px.length; i++, j += 4) px[i] = (rgba[j] * 299 + rgba[j + 1] * 587 + rgba[j + 2] * 114) / 1000;
    return { w, h, px };
  } finally {
    canvas.width = 0; canvas.height = 0;
  }
}

// PDF outline/bookmarks for navigation (bounded depth & count to prevent untrusted PDF DoS;
// abortable and parallelized with unknown-page (-1) resilience as in GrapheneOS PdfViewer outline.js + PR #811)
const MAX_OUTLINE_DEPTH = 16;
const MAX_OUTLINE_ITEMS = 500;
async function outline() {
  if (!doc) throw new Error("no document");
  const activeDoc = doc;
  const state = currentState;
  const abortController = new AbortController();
  if (state) state.aborts.add(abortController);
  try {
    const dest = await activeDoc.getOutline();
    abortController.signal.throwIfAborted();
    if (!Array.isArray(dest) || dest.length === 0) return { bookmarks: [] };
    const bookmarks = [];
    const pendingPages = [];
    const resolveInto = async (entry, rawDest) => {
      try {
        abortController.signal.throwIfAborted();
        let d = rawDest;
        if (typeof d === "string") d = await activeDoc.getDestination(d);
        abortController.signal.throwIfAborted();
        if (Array.isArray(d) && d[0] != null) {
          const ref = d[0];
          const idx = typeof ref === "object"
            ? await activeDoc.getPageIndex(ref)
            : (Number.isInteger(ref) ? ref : -1);
          abortController.signal.throwIfAborted();
          if (Number.isInteger(idx) && idx >= 0 && idx < activeDoc.numPages) {
            entry.page = idx + 1;
          }
        }
      } catch (_) {
        // Leave entry.page = -1 when a destination is missing or invalid (GrapheneOS PR #811).
      }
    };
    const flattenOutline = (items, level) => {
      if (!Array.isArray(items) || level > MAX_OUTLINE_DEPTH) return;
      for (const item of items) {
        if (bookmarks.length >= MAX_OUTLINE_ITEMS) return;
        const entry = {
          title: String((item && item.title) || "بدون عنوان").slice(0, 200),
          page: -1,
          level,
        };
        bookmarks.push(entry);
        if (item && item.dest != null) {
          pendingPages.push(resolveInto(entry, item.dest));
        }
        if (item && Array.isArray(item.items) && item.items.length > 0 && level < MAX_OUTLINE_DEPTH) {
          flattenOutline(item.items, level + 1);
        }
      }
    };
    flattenOutline(dest, 0);
    await Promise.all(pendingPages);
    abortController.signal.throwIfAborted();
    return { bookmarks };
  } catch (err) {
    return { bookmarks: [], error: String(err) };
  } finally {
    if (state) state.aborts.delete(abortController);
  }
}

// Where pdf.js lives: in a sandboxed frame of the reader page (messages to and from the page), or in a dedicated
// isolated web view of its own (BRIDGE: asks the app for its next job and replies to the app; never meets any UI page).
const BRIDGE = parent === window;
const ANDROID_BRIDGE = BRIDGE && /Android/.test(navigator.userAgent);
const VIEW = new URL("../view/", import.meta.url).href;
const SESSION = BRIDGE
  ? Array.from(crypto.getRandomValues(new Uint8Array(16)), b => b.toString(16).padStart(2, "0")).join("")
  : "";

let androidPort = null;
const androidPortReady = ANDROID_BRIDGE ? new Promise(resolve => {
  addEventListener("message", e => {
    if (e.source === null && e.data === "khana-pdf-port" && e.ports && e.ports[0]) {
      androidPort = e.ports[0];
      androidPort.start();
      resolve(androidPort);
    }
  });
}) : null;

function bytesToBase64(u8) {
  let s = "";
  for (let i = 0; i < u8.length; i += 0x8000) {
    s += String.fromCharCode(...u8.subarray(i, Math.min(u8.length, i + 0x8000)));
  }
  return btoa(s);
}

function sendViaPort(id, kind, again, body) {
  if (!androidPort) return;
  const ag = again ? "1" : "0";
  const hdr = `${id}:${SESSION}:${kind}:${ag}:`;
  if (typeof body === "string") {
    const CHUNK = 1_500_000;
    if (body.length <= CHUNK) {
      androidPort.postMessage("T" + hdr + body);
    } else {
      for (let off = 0; off < body.length; off += CHUNK) {
        androidPort.postMessage(`C${id}:${SESSION}:${body.slice(off, off + CHUNK)}`);
      }
      androidPort.postMessage("D" + hdr);
    }
    return;
  }
  const u8 = body instanceof Uint8Array ? body : new Uint8Array(body);
  const CHUNK = 1_500_000;
  for (let off = 0; off < u8.length; off += CHUNK) {
    androidPort.postMessage(`B${id}:${SESSION}:${bytesToBase64(u8.subarray(off, Math.min(u8.length, off + CHUNK)))}`);
  }
  androidPort.postMessage("E" + hdr);
}

async function send(m, transfer) {
  if (!BRIDGE) return parent.postMessage(m, "*", transfer || []);
  let kind, body = "", extra = "";
  if (m.needPassword) { kind = "password"; extra = m.again ? "&again=1" : ""; }
  else if (!m.ok) { kind = "error"; body = String(m.error); }
  else if (m.data instanceof Blob) { kind = m.data.type === "image/jpeg" ? "jpeg" : "png"; body = await m.data.arrayBuffer(); } // (bytes: WebKit gives the app no body for a Blob)
  else if (m.data && m.data.px) {
    kind = "gray";
    body = new Uint8Array(8 + m.data.px.length);
    const dv = new DataView(body.buffer);
    dv.setUint32(0, m.data.w, true); dv.setUint32(4, m.data.h, true); body.set(m.data.px, 8);
  } else { kind = "json"; body = JSON.stringify(m.data); }
  if (ANDROID_BRIDGE) {
    if (!androidPort) await androidPortReady;
    sendViaPort(String(m.id ?? ""), kind, !!m.again, body);
    return;
  }
  const url = `${VIEW}reply?id=${encodeURIComponent(String(m.id ?? ""))}&kind=${encodeURIComponent(kind)}&s=${SESSION}${extra}`;
  try {
    await fetch(url, { method: "POST", body });
  } catch (_) {
    try { await fetch(url, { method: "POST", body }); } catch (_) {}
  }
}
let work = Promise.resolve();
function handle(m) {
  if (m.op === "password") { if (passwordWaiter) passwordWaiter(m.cancel ? null : String(m.value ?? "")); return; }
  // Cancel in-flight renders and outline traversals immediately outside the serialized `work` queue.
  if (m.op === "close") abortState(m.pdf);
  else if (m.op === "open") { for (const k of docs.keys()) if (k !== m.keep) abortState(k); }
  work = work.catch(() => {}).then(async () => {
    const reply = (data, transfer) => send({ id: m.id, ok: true, data }, transfer);
    try {
      currentState = docs.get(m.pdf) || null;
      doc = currentState ? currentState.doc : null;
      if (m.op === "open") await reply(await open(m.data, m.id, m.pdf, m.keep));
      else if (m.op === "close") { await letGo(m.pdf); await reply({}); }
      else if (!doc) throw new Error("no document");
      else if (m.op === "text") await reply(await text(m.n));
      else if (m.op === "render") await reply(await render(m.n, m.width));
      else if (m.op === "gray") { const g = await gray(m.n, m.dpi); await reply(g, [g.px.buffer]); }
      else if (m.op === "outline") await reply(await outline());
      else throw new Error("unknown request");
    } catch (err) {
      await send({ id: m.id, ok: false, error: String((err && err.message) || err) });
    }
  });
}
if (BRIDGE) {
  (async () => {
    if (ANDROID_BRIDGE) await androidPortReady;
    for (;;) {
      try {
        const m = await (await fetch(`${VIEW}next?s=${SESSION}`)).json();
        if (!m.op) continue;
        if (m.op === "open") m.data = await (await fetch(`${VIEW}bytes?s=${SESSION}`)).arrayBuffer();
        handle(m); // (not awaited: the password for a PDF being opened comes as the next job)
      } catch (e) {
        await new Promise(r => setTimeout(r, 500));
      }
    }
  })();
} else {
  addEventListener("message", e => { if (e.source === parent) handle(e.data || {}); });
  send({ ready: true });
}
