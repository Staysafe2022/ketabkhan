// Adapted from GrapheneOS PdfViewer (viewer/js/polyfill.js) and extended for pdf.js 6.5.438.
// Loaded first by both frame.mjs and worker.mjs (before pdf.mjs / pdf.worker.mjs evaluate) so:
//   1. Network/exfiltration APIs are removed in both the frame and the PDF.js worker thread
//      before any pdf.js code executes (avoiding ESM import hoisting).
//   2. ES2024/ES2025/ES2026 methods used by pdf.js 6.5.438 work on Android WebView >= 133,
//      Windows WebView2, and macOS 13.4+ WebKit without TypeError crashes.

for (const k of [
  "RTCPeerConnection",
  "webkitRTCPeerConnection",
  "RTCDataChannel",
  "RTCSessionDescription",
  "RTCIceCandidate",
  "WebSocket",
  "WebTransport",
  "EventSource",
]) {
  try {
    Object.defineProperty(globalThis, k, { value: undefined, configurable: false, writable: false });
  } catch (_) {}
}
try {
  if (typeof navigator !== "undefined" && navigator.sendBeacon) {
    Object.defineProperty(navigator, "sendBeacon", { value: () => false, configurable: false, writable: false });
  }
} catch (_) {}

// Uint8Array.prototype.toHex — Chromium 140+, Safari 18.2+
if (!Uint8Array.prototype.toHex) {
  const hexNumbers = Array.from({ length: 256 }, (_, i) => i.toString(16).padStart(2, "0"));
  Uint8Array.prototype.toHex = function () {
    if (!(this instanceof Uint8Array)) throw new TypeError("Requires Uint8Array");
    let out = "";
    for (let i = 0; i < this.length; i++) out += hexNumbers[this[i]];
    return out;
  };
}

// Uint8Array.fromHex — Chromium 140+, Safari 18.2+
if (!Uint8Array.fromHex) {
  Uint8Array.fromHex = function (str) {
    if (typeof str !== "string") throw new TypeError("Expected hex string");
    if (str.length % 2 !== 0) throw new SyntaxError("Odd-length hex string");
    const out = new Uint8Array(str.length / 2);
    for (let i = 0; i < out.length; i++) {
      const byte = Number.parseInt(str.slice(i * 2, i * 2 + 2), 16);
      if (Number.isNaN(byte)) throw new SyntaxError("Invalid hex string");
      out[i] = byte;
    }
    return out;
  };
}

// Uint8Array.prototype.toBase64 — Chromium 140+, Safari 18.2+
if (!Uint8Array.prototype.toBase64) {
  Uint8Array.prototype.toBase64 = function (options) {
    if (!(this instanceof Uint8Array)) throw new TypeError("Requires Uint8Array");
    const length = this.length;
    const MAX_ARGUMENT_COUNT = 8192;
    let encoded;
    if (length < MAX_ARGUMENT_COUNT) {
      encoded = btoa(String.fromCharCode.apply(null, this));
    } else {
      const strBuf = [];
      for (let i = 0; i < length; i += MAX_ARGUMENT_COUNT) {
        const chunk = this.subarray(i, Math.min(i + MAX_ARGUMENT_COUNT, length));
        strBuf.push(String.fromCharCode.apply(null, chunk));
      }
      encoded = btoa(strBuf.join(""));
    }
    if (options && options.alphabet === "base64url") {
      encoded = encoded.replace(/\+/g, "-").replace(/\//g, "_");
    }
    if (options && options.omitPadding) {
      encoded = encoded.replace(/=+$/, "");
    }
    return encoded;
  };
}

// Uint8Array.fromBase64 — Chromium 140+, Safari 18.2+
if (!Uint8Array.fromBase64) {
  Uint8Array.fromBase64 = function (str, options) {
    if (typeof str !== "string") throw new TypeError("Expected base64 string");
    let clean = str.replace(/[\t\n\f\r ]+/g, "");
    if (options && options.alphabet === "base64url") {
      clean = clean.replace(/-/g, "+").replace(/_/g, "/");
    }
    const binary = atob(clean);
    const bytes = new Uint8Array(binary.length);
    for (let i = 0; i < binary.length; i++) bytes[i] = binary.charCodeAt(i) & 0xff;
    return bytes;
  };
}

// Map.prototype.getOrInsert / getOrInsertComputed — Chromium 145+, Safari 26+
if (!Map.prototype.getOrInsert) {
  Map.prototype.getOrInsert = function (key, defaultValue) {
    if (!this.has(key)) this.set(key, defaultValue);
    return this.get(key);
  };
}
if (!Map.prototype.getOrInsertComputed) {
  Map.prototype.getOrInsertComputed = function (key, callbackFunction) {
    if (!this.has(key)) this.set(key, callbackFunction(key));
    return this.get(key);
  };
}
if (!WeakMap.prototype.getOrInsert) {
  WeakMap.prototype.getOrInsert = function (key, defaultValue) {
    if (!this.has(key)) this.set(key, defaultValue);
    return this.get(key);
  };
}
if (!WeakMap.prototype.getOrInsertComputed) {
  WeakMap.prototype.getOrInsertComputed = function (key, callbackFunction) {
    if (!this.has(key)) this.set(key, callbackFunction(key));
    return this.get(key);
  };
}

// Math.sumPrecise — Chromium 147+, Safari 26.2+
if (typeof Math.sumPrecise !== "function") {
  Math.sumPrecise = function (iterable) {
    let sum = 0;
    let comp = 0;
    let seen = false;
    let allNegZero = true;
    for (const v of iterable) {
      if (typeof v !== "number") throw new TypeError("Math.sumPrecise requires numbers");
      seen = true;
      if (v !== 0 || 1 / v > 0) allNegZero = false;
      if (!Number.isFinite(v)) {
        sum += v;
        comp = 0;
        continue;
      }
      if (!Number.isFinite(sum)) continue;
      const t = sum + v;
      if (Number.isFinite(t)) {
        if (Math.abs(sum) >= Math.abs(v)) comp += (sum - t) + v;
        else comp += (v - t) + sum;
      }
      sum = t;
    }
    if (!seen || allNegZero) return -0;
    return Number.isFinite(sum) ? sum + comp : sum;
  };
}

// Promise.try — Chromium 128+, Safari 18.2+
if (typeof Promise.try !== "function") {
  Promise.try = function (fn, ...args) {
    return new this((resolve) => resolve(fn(...args)));
  };
}

// Promise.withResolvers — Chromium 119+, Safari 17.4+ (macOS 13.4 WebKit compatibility)
if (typeof Promise.withResolvers !== "function") {
  Promise.withResolvers = function () {
    let resolve;
    let reject;
    const promise = new this((res, rej) => {
      resolve = res;
      reject = rej;
    });
    return { promise, resolve, reject };
  };
}

// Set.prototype.intersection — Chromium 122+, Safari 17+ (macOS 13.4 WebKit compatibility)
if (!Set.prototype.intersection) {
  Set.prototype.intersection = function (other) {
    const out = new Set();
    if (!other || typeof other.has !== "function") return out;
    for (const value of this) {
      if (other.has(value)) out.add(value);
    }
    return out;
  };
}

// URL.parse — Chromium 126+, Safari 18+ (macOS 13.4–14.x WebKit compatibility)
if (typeof URL === "function" && typeof URL.parse !== "function") {
  URL.parse = function (url, base) {
    try {
      return arguments.length > 1 && base !== undefined ? new URL(url, base) : new URL(url);
    } catch (_) {
      return null;
    }
  };
}
