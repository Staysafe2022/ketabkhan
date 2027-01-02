// Adapted from GrapheneOS PdfViewer (viewer/js/worker.js):
// Load polyfills and strip network APIs before pdf.worker.mjs evaluates,
// and re-export pdf.worker.mjs so fake-worker fallback also finds WorkerMessageHandler.
import "./polyfill.js";
export * from "./pdf.worker.mjs";
