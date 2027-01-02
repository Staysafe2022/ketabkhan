"use strict";
// Defense-in-depth offline lock: disable outbound real-time/beacon network APIs on all platforms.
for (const k of ["RTCPeerConnection", "webkitRTCPeerConnection", "RTCDataChannel", "RTCSessionDescription", "RTCIceCandidate", "WebSocket", "WebTransport", "EventSource"]) {
  try { Object.defineProperty(window, k, { value: undefined, configurable: false, writable: false }); } catch (_) {}
}
try { if (navigator.sendBeacon) Object.defineProperty(navigator, "sendBeacon", { value: () => false, configurable: false, writable: false }); } catch (_) {}
// (the token comes in a meta tag: the page has no inline script, so its policy can forbid them; scrub from DOM right after reading)
const _tokenMeta = document.querySelector("meta[name=khana-token]");
const TOKEN = _tokenMeta ? _tokenMeta.content : "";
if (_tokenMeta) { _tokenMeta.content = ""; _tokenMeta.remove(); }
const $ = id => document.getElementById(id);
const fa = n => String(n).replace(/\d/g, d => "۰۱۲۳۴۵۶۷۸۹"[d]);
// (numbers typed in a box are Farsi digits; whatever digits are typed are read: ۱۲, 12 and ١٢ are all twelve)
const latinDigits = t => String(t).replace(/[۰-۹]/g, d => "۰۱۲۳۴۵۶۷۸۹".indexOf(d)).replace(/[٠-٩]/g, d => "٠١٢٣٤٥٦٧٨٩".indexOf(d));
const numOf = v => parseInt(latinDigits(v).replace(/\D/g, ""), 10) || 0;
const esc = s => String(s ?? "").replace(/[&<>"']/g, c => ({"&":"&amp;","<":"&lt;",">":"&gt;",'"':"&quot;","'":"&#39;"}[c]));
const reEsc = s => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

async function api(path, opts = {}) {
  try {
    const res = await fetch(path, { ...opts, headers: { "X-Khana-Token": TOKEN, ...(opts.headers || {}) } });
    if (!res.ok) {
      // (the app is locked: the lock screen comes up, web/lock.js)
      if (res.status === 423 && window.khanaLockHit) window.khanaLockHit();
      let msg = "خطا";
      try { msg = (await res.json()).error || msg; } catch (e) {}
      const err = new Error(msg);
      err.status = res.status;
      if (res.status === 423) err.locked = true;
      throw err;
    }
    return res;
  } catch (err) {
    if (err instanceof TypeError) {
      throw new Error("خطا در ارتباط با بخش داخلی کتاب‌خوان. برنامه را ببندید و دوباره باز کنید.");
    }
    throw err;
  }
}
const jget = async p => (await api(p)).json();
const jpost = async (p, body) => (await api(p, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body) })).json();
// A sound stopped just as it begins is no fault, though the browser then refuses play(), in its own English words.
const playSound = a => a.play().catch(e => { if (e.name !== "AbortError") throw new Error("پخش صدا انجام نشد."); });
// A sound asked for with a button (a voice's sample, a word, a file) may take seconds to come. It is played only if nothing was begun
// meanwhile – a book's reading, another sound – and its window is still open: coming late, it stopped the reading or spoke over it.
let soundsAsked = 0;
function askedSound(panel) {
  const mine = ++soundsAsked, run = reader.run;
  return () => mine === soundsAsked && run === reader.run && !(panel && panel.hidden) && !document.body.classList.contains("locked");
}
// And what such a button says (a word's meaning may take a quarter of a minute) ends with its window, or when something else begins.
let saying = null;  // { panel, stop }
function hush() { const s = saying; saying = null; if (s) try { s.stop(); } catch (e) {} }

const S = { settings: {}, voices: [], doc: null, page: 1, view: "text", paras: [], loadSeq: 0 };
// The last «close» sent to the app. The next book waits until it is answered: coming late, it shut the book opened after it (an empty page).
let closing = Promise.resolve();
// the best group (the reader's own voice and voice 2) comes first in every voice list
const VOICE_GROUPS = [["best", "مدل‌های صدا"], ["mine", "صدای من"], ["natural", "صداهای دیگر"]];
// voice 14: the main voice
const SUGGESTED_VOICE = "seda14";

/* ---------------- settings ---------------- */
function wordGapOf(s) {
  const v = s.wordSpacing;
  if (v === "wide") return 0.25;
  if (v === "wider") return 0.5;
  const n = Number(v);
  return Number.isFinite(n) ? Math.min(1, Math.max(0, n)) : 0;
}
function lineFocusOf(s) { const n = Number(s.lineFocus); return [1, 3, 5].includes(n) ? n : 0; }
// Line focus: while the voice reads, the lines round the word being heard stay clear
// and the rest of the text is veiled. Two veils sit inside the text sheet, so they
// scroll with it; they move only when the word changes line or the text is laid out anew.
function placeLineFocus(word) {
  const tv = $("textView");
  if (!tv) return;
  const n = lineFocusOf(S.settings || {});
  let rd; try { rd = reader; } catch (e) { return; }  // (settings are applied once before the reader exists)
  const w = word || rd.shownWord;
  const on = n > 0 && rd.active && w && w.isConnected && S.view === "text" && tv.contains(w);
  let top = tv.querySelector(":scope > .lf-veil.top"), bot = tv.querySelector(":scope > .lf-veil.bot");
  if (!on) { if (top) top.remove(); if (bot) bot.remove(); tv.classList.remove("line-focus"); return; }
  if (!top) { top = document.createElement("div"); top.className = "lf-veil top"; top.setAttribute("aria-hidden", "true"); tv.appendChild(top); }
  if (!bot) { bot = document.createElement("div"); bot.className = "lf-veil bot"; bot.setAttribute("aria-hidden", "true"); tv.appendChild(bot); }
  tv.classList.add("line-focus");
  const box = tv.getBoundingClientRect(), r = w.getClientRects()[0] || w.getBoundingClientRect();
  const cs = getComputedStyle(tv);
  const lh = parseFloat(cs.fontSize) * (Number(S.settings.lineHeight) || 2.2);
  const mid = (r.top + r.bottom) / 2 - box.top;
  const half = n * lh / 2;
  const a = Math.max(0, mid - half), b = Math.min(tv.scrollHeight, mid + half);
  top.style.height = a + "px";
  bot.style.top = b + "px";
}
addEventListener("resize", () => placeLineFocus());
// (the looks to choose from; anything else follows the system: light or dark)
// (modern: the 2026 design, the default for a new install; a saved choice is kept)
const THEMES = ["modern", "moderndark", "modernblack", "auto", "light", "sepia", "dark", "night", "black", "blackyellow", "glass", "glassdark", "depth", "depthdark"];
// Whether the look in use is a dark one: data-dark, which the colours of icons and accents go by. «خودکار» follows the device:
// on Android what the shell says of the phone (data-osdark), because the page's own question is answered there by the app's
// launch window, which is always black; elsewhere the page's own question.
const DARK_THEMES = ["moderndark", "modernblack", "dark", "night", "black", "blackyellow", "glassdark", "depthdark"];
const osDark = window.matchMedia ? matchMedia("(prefers-color-scheme: dark)") : null;
function markDark() {
  const d = document.documentElement.dataset;
  const device = !!(osDark && osDark.matches);
  const dark = DARK_THEMES.includes(d.theme) || d.theme === "auto" && device ? "1" : "0";
  if (d.dark !== dark) d.dark = dark;
}
new MutationObserver(markDark).observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });
if (osDark) osDark.addEventListener("change", markDark);
function applySettings() {
  const s = S.settings;
  const uiScale = [1, 1.15, 1.3, 1.5].includes(Number(s.uiScale)) ? Number(s.uiScale) : 1;
  document.documentElement.style.setProperty("--ui-scale", String(uiScale));
  document.documentElement.dataset.lowvision = s.lowVision ? "1" : "0";
  $("lowVisionTop").setAttribute("aria-pressed", String(!!s.lowVision));
  $("lowVisionSwitch").checked = !!s.lowVision;
  $("lowVisionPanelSwitch").checked = !!s.lowVision;
  $("visionBtn").classList.toggle("on", !!s.lowVision);
  $("visionBtn").setAttribute("aria-label", "تنظیمات خواندن برای دید کم؛ حالت دید کم " + (s.lowVision ? "روشن است" : "خاموش است"));
  document.querySelectorAll("input[name=lvColor]").forEach(r => r.checked = r.value === (s.lowVisionColor === "white" ? "white" : "yellow"));
  document.body.classList.toggle("focus-reading", !!s.focusMode);
  { const n = [...$("focusBtn").childNodes].reverse().find(x => x.nodeType === 3); if (n) n.textContent = s.focusMode ? "همه‌ی ابزارها" : "نمای خلوت"; }
  $("focusBtn").setAttribute("aria-pressed", String(!!s.focusMode));
  document.querySelectorAll('[data-ui-scale]').forEach(b => b.setAttribute('aria-pressed', String(Number(b.dataset.uiScale) === uiScale)));
  document.querySelectorAll('[data-vision-theme]').forEach(b => b.setAttribute('aria-pressed', String(b.dataset.visionTheme === s.theme)));
  document.documentElement.style.setProperty("--fs", s.fontSize + "px");
  const lineHeight = Math.min(3, Math.max(1.5, Number(s.lineHeight) || 2.2));
  document.documentElement.style.setProperty("--reader-line-height", String(lineHeight));
  // (1.29) the space between the words of the book: wider helps tired eyes and readers who lose their place in a line
  // (older versions kept three steps by name; now any width from 0 to 1em)
  const ws = wordGapOf(s);
  document.documentElement.style.setProperty("--word-gap", ws > 0 ? ws + "em" : "normal");
  $("wordGap").value = ws;
  $("wordGapVal").textContent = ws > 0 ? "+" + fa(Math.round(ws * 100)) + "٪" : "معمولی";
  $("wordGap").setAttribute("aria-valuetext", $("wordGapVal").textContent);
  document.querySelectorAll("[data-word-gap]").forEach(b => b.setAttribute("aria-pressed", String(Math.abs(Number(b.dataset.wordGap) - ws) < 0.01)));
  const pg = Math.min(3, Math.max(0.4, Number(s.paraGap) || 0.72));
  document.documentElement.style.setProperty("--para-gap", pg + "em");
  $("paraGap").value = pg;
  $("paraGapVal").textContent = fa(pg.toFixed(1)) + " خط";
  $("paraGap").setAttribute("aria-valuetext", $("paraGapVal").textContent);
  const lf = lineFocusOf(s);
  document.querySelectorAll("input[name=lineFocus]").forEach(r => r.checked = Number(r.value) === lf);
  document.querySelectorAll("[data-line-focus]").forEach(b => b.setAttribute("aria-pressed", String(Number(b.dataset.lineFocus) === lf)));
  placeLineFocus();
  $("lineHeight").value = lineHeight;
  $("lineHeightVal").textContent = fa(lineHeight.toFixed(1));
  $("lineHeight").setAttribute("aria-valuetext", fa(lineHeight.toFixed(1)) + " برابر اندازه‌ی قلم");
  // (the text's own page: its width in letters' widths, 100 is the whole window; the room round the text, 100 is as it was made)
  const pw = Math.min(100, Math.max(26, Number(s.pageWidth) || 46)), pm = Math.min(200, Math.max(20, Number(s.pageMargin) || 100));
  document.documentElement.style.setProperty("--pw", pw >= 100 ? "100%" : Math.round(pw * 21) + "px");
  // (the sheet's largest width, ready to use: a length times a length is not valid CSS, so the sheet's rule cannot compute it)
  document.documentElement.style.setProperty("--sheet-max", pw >= 100 ? "100%" : Math.round(pw * 21) + 120 + "px");
  document.documentElement.style.setProperty("--pm", String(pm / 100));
  $("pageWidth").value = pw; $("pageWidthVal").textContent = pw >= 100 ? "تمام پهنا" : fa(pw);
  $("pageMargin").value = pm; $("pageMarginVal").textContent = fa(pm) + "٪";
  $("clickSound").checked = !!s.clickSound;
  $("sentenceLines").checked = !!s.sentenceLines;
  $("wordMarks").checked = !!s.wordMarks;
  // (the Mac and Windows guard their window against screenshots and recording; the phone adds its own box in android.js)
  $("shotsField").hidden = !/Macintosh|Windows/.test(navigator.userAgent) || /Android/.test(navigator.userAgent);
  $("allowShotsMac").checked = !!s.allowScreenshots;
  $("centerWord").checked = !!s.centerWord;
  for (const [k, d] of [["simpleMode", "simple"], ["captionOn", "caption"], ["strongMark", "strong"]]) {
    $(k).checked = !!s[k]; document.documentElement.dataset[d] = s[k] ? "1" : "0";
  }
  if (!s.captionOn) $("caption").hidden = true;
  document.documentElement.dataset.center = s.centerWord ? "1" : "0";
  $("speed").value = s.speed; $("speedVal").textContent = pct(s.speed);
  $("speedChip").textContent = pct(s.speed);
  $("speedChip").classList.toggle("changed", Number(s.speed) !== 1);
  $("speedChip").setAttribute("aria-label", "سرعت " + pct(s.speed) + "؛ برای سرعت عادی بزنید");
  const rawTheme = s.theme === undefined ? "modern" : s.theme;
  const chosenTheme = rawTheme === "hc" || rawTheme === "highContrast" || rawTheme === "blackYellow" ? "blackyellow" : rawTheme;
  document.documentElement.dataset.theme = THEMES.includes(chosenTheme) ? chosenTheme : "auto";
  markDark();
  document.querySelectorAll("input[name=comma]").forEach(r => r.checked = r.value === (s.commaPause || "short"));
  document.querySelectorAll("input[name=sentence]").forEach(r => r.checked = r.value === (s.sentencePause || "normal"));
  document.querySelectorAll("input[name=theme]").forEach(r => r.checked = r.value === (THEMES.includes(chosenTheme) ? chosenTheme : "auto"));
  const extraTheme = document.querySelector('.theme-more');
  if (extraTheme) extraTheme.open = !!document.querySelector('.theme-more input[name="theme"]:checked');
  const ACCENTS = ["khana", "blue", "green", "orange", "pink", "purple", "teal", "red"];
  // (1.29: «آبی» had no colour of its own and showed the theme's own colour; a saved «آبی» from before is that colour, «رنگ پوسته»)
  if (s.accent === "blue" && !s.accentFixed) { s.accent = "khana"; s.accentFixed = true; }
  const accent = ACCENTS.includes(s.accent) ? s.accent : "khana";
  document.documentElement.dataset.accent = accent;
  document.querySelectorAll("input[name=accent]").forEach(r => r.checked = r.value === accent);
  const iconStyle = ["flat", "line", "material", "ios", "glossy"].includes(s.iconStyle) ? s.iconStyle : "ios";
  document.documentElement.dataset.icons = iconStyle;
  document.querySelectorAll("input[name=iconStyle]").forEach(r => r.checked = r.value === iconStyle);
  const corners = ["soft", "sharp"].includes(s.corners) ? s.corners : "round";
  document.documentElement.dataset.corners = corners;
  document.querySelectorAll("input[name=corners]").forEach(r => r.checked = r.value === corners);
  $("startSound").checked = s.startSound !== false;
  document.documentElement.dataset.text3d = s.text3d ? "1" : "0";
  $("text3d").checked = !!s.text3d;
  const chosenFont = ["vazir", "vazirbold", "vazirlight", "naskh", "system"].includes(s.font) ? s.font : "vazir";
  document.documentElement.dataset.font = chosenFont;
  document.querySelectorAll("input[name=font]").forEach(r => r.checked = r.value === chosenFont);
  document.querySelectorAll("[data-speed]").forEach(b => b.classList.toggle("on", Number(b.dataset.speed) === Number(s.speed) && b.id !== "speedReset"));
  $("fontSize").value = s.fontSize; $("fontVal").textContent = fa(s.fontSize);
  $("fontChip").textContent = fa(s.fontSize);
  $("fontChip").setAttribute("aria-label", "اندازه‌ی متن " + fa(s.fontSize) + "؛ بازگشت به ۲۱");
  $("fontDown").disabled = Number(s.fontSize) <= 14;
  $("fontUp").disabled = Number(s.fontSize) >= 72;
  $("voice").value = s.voice;
  if (typeof syncVoiceUI === "function") syncVoiceUI();
  applyCursor(s.cursor || "large");
  document.querySelectorAll("input[name=cursor]").forEach(r => r.checked = r.value === (s.cursor || "large"));
  $("autoNext").checked = !!s.autoNext;
  if ($("speakUi")) $("speakUi").checked = !!s.speakUi;
  // the back and forward buttons: what they skip, on the buttons and in their names
  {
    const u = skipUnit();
    if ($("backStepSel")) $("backStepSel").value = String(u);
    const mark = u > 0 ? fa(u) : u === -1 ? "¶" : u === -2 ? "ص" : "ف";
    if ($("stepBackNum")) $("stepBackNum").textContent = mark;
    if ($("stepFwdNum")) $("stepFwdNum").textContent = mark;
    if ($("stepBack")) { const name = "برگشت " + skipWords(u) + " به عقب"; $("stepBack").setAttribute("aria-label", name); $("stepBack").title = `${name} (Option + →)`; }
    if ($("stepFwd")) { const name = "رفتن " + skipWords(u) + " به جلو"; $("stepFwd").setAttribute("aria-label", name); $("stepFwd").title = `${name} (Option + ←)`; }
  }
  if ($("turnSounds")) $("turnSounds").checked = !!s.turnSounds;
  $("naturalTone").checked = s.naturalTone !== false;
  if ($("skipNoise")) $("skipNoise").checked = s.skipNoise !== false;
  syncCastUI();
  if ($("poetryMode")) $("poetryMode").checked = !!s.poetryMode;
  if ($("showWaitReason")) $("showWaitReason").checked = s.showWaitReason !== false;
  if ($("smoothExtra")) $("smoothExtra").checked = s.smoothBuffer === "extra";
  if ($("readAheadBox")) {
    // («pages» and «all» are the phone's own; on a computer «smoothExtra» does the first)
    const phone = /Android/i.test(navigator.userAgent);
    document.querySelectorAll("#readAheadBox .phone-only").forEach(el => { el.hidden = !phone; });
    const readAhead = (phone ? ["now", "page", "pages", "all"] : ["now", "page"]).includes(s.readAhead) ? s.readAhead : "now";
    document.querySelectorAll('input[name="readAhead"]').forEach(r => r.checked = r.value === readAhead);
  }
  const trq = document.querySelector(`input[name=trQuality][value="${s.trQuality === "accurate" ? "accurate" : "fast"}"]`);
  if (trq) trq.checked = true;
  $("autoPlay").checked = !!s.autoPlay;
  document.documentElement.dataset.hl = s.highlight || "yellow";
  document.querySelectorAll("input[name=hl]").forEach(r => r.checked = r.value === (s.highlight || "yellow"));
  document.documentElement.dataset.fc = s.frameColor || "text";
  document.querySelectorAll("input[name=fc]").forEach(r => r.checked = r.value === (s.frameColor || "text"));
  $("frameField").hidden = s.highlight !== "frame";
  $("persianYeh").checked = !!s.persianYeh;
  $("reversed").checked = !!s.reversed;
  $("bitrate").value = String(s.bitrate);
  const v = S.voices.find(x => x.id === s.voice);
  renderMultiVoiceExport();
  syncExportControls();
  if (!isDocSave()) {
    const mvOn = !!s.exportMultiVoice && typeof exportVoiceIds === "function";
    const mvIds = mvOn ? exportVoiceIds() : [];
    if (s.exportCastVoices) {
      $("mp3Voice").textContent = `راوی: ${v ? v.name : "-"}، شخصیت‌ها با صداهای دیگر · سرعت ${pct(s.speed)} · ${fa(s.bitrate)} کیلوبیت`;
    } else if (mvOn && mvIds.length >= 2) {
      const names = mvIds.map(id => (S.voices.find(x => x.id === id) || {}).name || id).join(" ← ");
      $("mp3Voice").textContent = `خواندن نوبتی با ${fa(mvIds.length)} مدل صدا: ${names} · سرعت ${pct(s.speed)} · ${fa(s.bitrate)} کیلوبیت`;
    } else {
      $("mp3Voice").textContent = "صدا: " + (v ? v.name : "-") + " · سرعت " + pct(s.speed) + " · " + fa(s.bitrate) + " کیلوبیت (از تنظیمات)";
    }
  }
  document.documentElement.classList.remove("boot-dark");
}
let saveT;
// (saved without re-applying the look: for settings that change nothing on screen)
function keepSettings() { clearTimeout(saveT); saveT = setTimeout(() => jpost("/api/settings", S.settings).catch(() => {}), 300); }
function setSetting(k, v, reloadText) {
  S.settings[k] = v; applySettings();
  clearTimeout(saveT); saveT = setTimeout(() => jpost("/api/settings", S.settings).catch(() => {}), 300);
  if (reloadText && S.doc) loadPage(S.page, true);
}
// speech is prepared well ahead, so a new voice or speed restarts reading at the sentence being heard
let restartT;
let restartGen = 0; // (a newer change cancels an older one still waiting for its sentences)
function restartReading(immediate = false, reason = "") {
  clearTimeout(restartT);
  const gen = ++restartGen;
  if (!reader.active) return;
  if (reason && window.setReadingWait) window.setReadingWait(reason);
  const runRestart = async () => {
    if (!reader.active) return;
    dropOldSpeech();
    reader.restarting = gen;
    try { await restartNow(gen, reason); } finally { if (reader.restarting === gen) reader.restarting = 0; }
  };
  if (immediate) runRestart();
  else restartT = setTimeout(runRestart, 350);
}
async function restartNow(gen, reason = "") {
  {
    const now = actx ? actx.currentTime : 0;
    // (1.29 deep check: before the first sentence is heard nothing is playing yet; the next piece of the queue is where reading
    // started, not the top of the page)
    const piece = reader.playing.find(u => now < u.t1) || reader.playing[reader.playing.length - 1] || reader.queue[reader.next] || reader.queue[reader.queue.length - 1];
    const wasPaused = reader.paused;
    if (piece && piece.p < 0) return;  // (the closing «پایان متن.»: nothing is left to read again)
    // A new voice (or speed, or pause): the sentence being said is finished first, while the next two are already made in the
    // new way; then the reading goes on with them at once. (Before: the sound was cut and the first new sentence made from
    // nothing, a silence of several seconds. If the sentences are not ready in time, it goes on as before.)
    if (piece && !wasPaused && actx && piece.p >= 0 && piece.page === S.page && piece.t1 > now) {
      const k = reader.queue.indexOf(piece), next = k >= 0 ? reader.queue[k + 1] : undefined;
      if (next && next.p >= 0 && next.page === S.page) {
        const run = reader.run;
        try {
          if (castOn()) await findCast(S.page, S.paras);
          const warm = piecesFor(S.page, S.paras, next.p, againFrom(next), soundSoon("now")).slice(0, 2).reverse().map(q => {
            const w = speechBuffer(q.text, run, true, q.near);
            if (w.owner) w.owner.keep = true;
            return w.catch(() => {});
          });
          await Promise.race([Promise.all(warm), sleep(Math.max(0, (piece.t1 - now) * 1000))]);
          if (!reader.active || reader.run !== run || gen !== restartGen) return;
          // (1.29 deep check: paused meanwhile: the full restart below, which keeps the pause; before, the change was lost and
          // up to 30 s of old speech stayed queued)
          if (!reader.paused) {
            const wait = piece.t1 - actx.currentTime;
            if (wait > 0.05) await sleep(wait * 1000);
            if (!reader.active || reader.run !== run || gen !== restartGen) return;
          }
          if (reader.paused) { readFrom(next.p, againFrom(next), { reason, readAhead: "now" }); actx.suspend(); reader.paused = true; setPlayButton(); return; }
          readFrom(next.p, againFrom(next), { reason, readAhead: "now" });
          return;
        } catch (e) { if (!reader.active || reader.run !== run || gen !== restartGen) return; }
      }
    }
    if (piece && piece.page !== S.page) showPage(piece.page, reader.pageParas[piece.page], !reader.partial[piece.page]);
    // (still preparing the page, nothing heard yet: the page is prepared again in the new way; otherwise the reading just goes on)
    const readAhead = reader.next === 0 ? undefined : "now";
    if (piece && piece.p >= 0) readFrom(piece.p, againFrom(piece), { reason, readAhead }); else readFrom(0, 0, { reason, readAhead });
    if (wasPaused) { actx.suspend(); reader.paused = true; setPlayButton(); }
  }
}
function syncVoiceUI() {
  const cur = S.settings.voice;
  $("voice").value = cur;
  const v = (S.voices || []).find(x => x.id === cur);
  if ($("dockVoiceName")) $("dockVoiceName").textContent = v ? v.name : "مدل صدا";
  if ($("dockVoiceTag")) $("dockVoiceTag").textContent = "";
  document.querySelectorAll(".voice-card").forEach(c => {
    const on = c.dataset.voice === cur;
    c.classList.toggle("active", on);
    c.setAttribute("aria-checked", String(on));
  });
  const nat = S.settings.naturalTone !== false;
  if ($("vpNaturalTone")) $("vpNaturalTone").checked = nat;
  const cp = S.settings.commaPause || "short", sp = S.settings.sentencePause || "normal";
  const rhythm = ((cp === "tight" || cp === "short") && sp === "short") ? "fast" : ((cp === "wide" || cp === "long") && sp === "long") ? "calm" : ((cp === "short" || cp === "normal") && sp === "normal") ? "normal" : "";
  document.querySelectorAll("input[name=vpRhythm]").forEach(r => r.checked = r.value === rhythm);
}
let voiceWarmGeneration = 0;
function selectVoice(id, restart = true) {
  if (!id) return;
  const changed = S.settings.voice !== id;
  setSetting("voice", id);
  syncVoiceUI();
  syncCastUI();
  if (changed) {
    clearSayWordUrl();
    clearTtsCache();
    const generation = ++voiceWarmGeneration;
    api("/api/voice_warm", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ voice: id }) })
      .catch(() => {})
      .finally(() => {
        if (generation !== voiceWarmGeneration || S.settings.voice !== id) return;
        if (restart) restartReading(true, "در حال تعویض صدا…");
      });
  }
}
$("voice").onchange = e => selectVoice(e.target.value);
if ($("dockVoiceBtn")) {
  $("dockVoiceBtn").onclick = () => {
    syncVoiceUI();
    setDockPanel(false, $("dockMore"));
    openPanel("voicePanel");
    $("dockVoiceBtn").setAttribute("aria-expanded", "true");
  };
  new MutationObserver(() => {
    if ($("voicePanel").hidden) $("dockVoiceBtn").setAttribute("aria-expanded", "false");
  }).observe($("voicePanel"), { attributes: true, attributeFilter: ["hidden"] });
}
// reading speed: 0.5× to 2×; the slider, the −/+ buttons, the presets and the Speed menu all come here
// (shown in percent: ۱۰۰٪ is normal; the −/+ buttons go one percent at a time, the menu's keys five)
const pct = v => fa(Math.round(Number(v) * 100)) + "٪";
const SPEED_MIN = 0.5, SPEED_MAX = 2, SPEED_STEP = 0.01, SPEED_KEY_STEP = 0.05;
function setSpeed(v, quiet) {
  v = Math.round(Math.min(SPEED_MAX, Math.max(SPEED_MIN, Number(v) || 1)) * 100) / 100;
  if (v === Number(S.settings.speed)) { if (!quiet) toast("سرعت " + pct(v)); return; }
  setSetting("speed", v); clearTtsCache(); restartReading(); showBookTime();
  if (!quiet) toast(v === 1 ? "سرعت عادی (۱۰۰٪)" : "سرعت " + pct(v));
}
const resetSpeed = () => setSpeed(1);
$("speed").oninput = e => setSpeed(+e.target.value, true);
$("slower").onclick = () => setSpeed(Number(S.settings.speed) - SPEED_STEP);
$("faster").onclick = () => setSpeed(Number(S.settings.speed) + SPEED_STEP);
$("speedChip").onclick = resetSpeed;
document.querySelectorAll("[data-speed]").forEach(b => b.onclick = () => setSpeed(+b.dataset.speed));
function setFontSize(v) { setSetting("fontSize", Math.min(72, Math.max(14, Math.round(v)))); }
$("fontDown").onclick = () => setFontSize(Number(S.settings.fontSize) - 2);
$("fontUp").onclick = () => setFontSize(Number(S.settings.fontSize) + 2);
$("fontChip").onclick = () => setFontSize(21);
// commands from the app's menu bar (src/main.rs)
// (a key the page answers may also reach the Mac's menu: the same command twice within a moment is done once)
const lastCmd = { name: "", at: 0 };
function onceNow(name) { const t = Date.now(); if (lastCmd.name === name && t - lastCmd.at < 450) return false; lastCmd.name = name; lastCmd.at = t; return true; }
window.khanaMenu = cmd => {
  if (document.body.classList.contains("locked")) return;
  if (["speak-ui", "where", "book-search", "mark-here", "marks", "contents", "go-page", "skip-back", "skip-fwd", "chapter-next", "chapter-prev", "playpause", "play", "pause"].includes(cmd) && !onceNow(cmd)) return;
  if (cmd === "stop") stopReading();
  else if (cmd === "speak-ui") setSpeakUi(!(S.settings && S.settings.speakUi));
  else if (cmd === "where") whereAmI();
  else if (cmd === "book-search") openBookSearch();
  else if (cmd === "mark-here") markHereNow();
  else if (cmd === "marks") openMarks();
  else if (cmd === "contents") openToc(false);
  else if (cmd === "go-page") openToc(true);
  else if (cmd === "skip-back") { if (reader.active) window.stepBack(); }
  else if (cmd === "skip-fwd") { if (reader.active) window.stepFwd(); }
  else if (cmd === "chapter-next") window.jumpChapter(1);
  else if (cmd === "chapter-prev") window.jumpChapter(-1);
  // (the Mac's play key, headphones, Control Center: play, pause, or the one that is not happening now)
  else if (cmd === "play") { if (S.doc && (!reader.active || reader.paused)) $("play").click(); }
  else if (cmd === "pause") { if (reader.active && !reader.paused) $("play").click(); }
  // (the reading notification's pause, Android: the play button pauses and goes on)
  else if (cmd === "playpause") { if (reader.active || (S.doc && !$("play").disabled)) $("play").click(); }
  else if (cmd === "speed-reset") resetSpeed();
  else if (cmd === "speed-up") setSpeed(Number(S.settings.speed) + SPEED_KEY_STEP);
  else if (cmd === "speed-down") setSpeed(Number(S.settings.speed) - SPEED_KEY_STEP);
  else if (cmd === "font-up") setFontSize(Number(S.settings.fontSize) + 2);
  else if (cmd === "font-down") setFontSize(Number(S.settings.fontSize) - 2);
  else if (cmd === "settings") openPanel("settings");
  else if (cmd === "mp3") { if (S.doc) $("mp3Btn").click(); else toast("اول یک فایل را باز کنید."); }
  else if (cmd === "pdf") {
    if (!S.doc) toast("اول یک فایل را باز کنید.");
    else if (!S.doc.canTranslate) toast(S.doc.lang && S.doc.lang !== "fa" ? "این نسخه بدون مدل ترجمه‌ی آفلاین ساخته شده است." : "این سند فارسی است و ترجمه لازم ندارد.");
    else $("pdfBtn").click();
  }
};
$("fontSize").oninput = e => setSetting("fontSize", +e.target.value);
$("lineHeight").oninput = e => setSetting("lineHeight", +e.target.value);
document.querySelectorAll("input[name=cursor]").forEach(r => r.onchange = () => setSetting("cursor", r.value));
$("autoNext").onchange = e => { setSetting("autoNext", e.target.checked); restartReading(); };
if ($("speakUi")) $("speakUi").onchange = e => setSpeakUi(e.target.checked);
if ($("backStepSel")) $("backStepSel").onchange = e => setSetting("backStep", Number(e.target.value) || 15);
if ($("turnSounds")) $("turnSounds").onchange = e => { setSetting("turnSounds", e.target.checked); if (e.target.checked) { turnTone(false); loadChapters().catch(() => {}); } };
$("naturalTone").onchange = e => { setSetting("naturalTone", e.target.checked); syncVoiceUI(); clearTtsCache(); bufCache.clear(); restartReading(); };
if ($("skipNoise")) $("skipNoise").onchange = e => { setSetting("skipNoise", e.target.checked); clearTtsCache(); bufCache.clear(); restartReading(); };
if ($("castVoices")) $("castVoices").onchange = e => { setSetting("castVoices", e.target.checked); clearTtsCache(); bufCache.clear(); restartReading(); };
if ($("poetryMode")) $("poetryMode").onchange = e => { setSetting("poetryMode", e.target.checked); clearTtsCache(); bufCache.clear(); restartReading(); };
if ($("vpNaturalTone")) $("vpNaturalTone").onchange = e => { setSetting("naturalTone", e.target.checked); $("naturalTone").checked = e.target.checked; clearTtsCache(); bufCache.clear(); restartReading(); };
document.querySelectorAll("input[name=vpRhythm]").forEach(r => r.onchange = () => {
  // the three must be clearly different to the ear: almost no pause, the usual pauses, long pauses
  const map = { fast: ["short", "short"], normal: ["normal", "normal"], calm: ["long", "long"] };
  const [cp, sp] = map[r.value] || ["normal", "normal"];
  setSetting("commaPause", cp);
  setSetting("sentencePause", sp);
  document.querySelectorAll("input[name=comma]").forEach(x => x.checked = x.value === cp);
  document.querySelectorAll("input[name=sentence]").forEach(x => x.checked = x.value === sp);
  clearSayWordUrl();
  clearTtsCache(); restartReading();
});
if ($("showWaitReason")) $("showWaitReason").onchange = e => { setSetting("showWaitReason", e.target.checked); if (!e.target.checked && window.setReadingWait) window.setReadingWait(""); };
if ($("smoothExtra")) $("smoothExtra").onchange = e => setSetting("smoothBuffer", e.target.checked ? "extra" : "normal");
document.querySelectorAll('input[name="readAhead"]').forEach(r => r.onchange = () => { setSetting("readAhead", r.value); restartReading(); });
document.querySelectorAll("input[name=trQuality]").forEach(r => r.onchange = () => { setSetting("trQuality", r.value); pageCache.clear(); });
$("autoPlay").onchange = e => setSetting("autoPlay", e.target.checked);
document.querySelectorAll("input[name=hl]").forEach(r => r.onchange = () => setSetting("highlight", r.value));
document.querySelectorAll("input[name=fc]").forEach(r => r.onchange = () => setSetting("frameColor", r.value));
document.querySelectorAll("input[name=comma]").forEach(r => r.onchange = () => { setSetting("commaPause", r.value); syncVoiceUI(); clearTtsCache(); restartReading(); });
document.querySelectorAll("input[name=sentence]").forEach(r => r.onchange = () => { setSetting("sentencePause", r.value); syncVoiceUI(); restartReading(); });
document.querySelectorAll("input[name=theme]").forEach(r => r.onchange = () => setSetting("theme", r.value));
document.querySelectorAll("input[name=font]").forEach(r => r.onchange = () => setSetting("font", r.value));
document.querySelectorAll("input[name=accent]").forEach(r => r.onchange = () => { S.settings.accentFixed = true; setSetting("accent", r.value); });
document.querySelectorAll("input[name=iconStyle]").forEach(r => r.onchange = () => setSetting("iconStyle", r.value));
document.querySelectorAll("input[name=corners]").forEach(r => r.onchange = () => setSetting("corners", r.value));
$("startSound").onchange = e => setSetting("startSound", e.target.checked);
$("text3d").onchange = e => setSetting("text3d", e.target.checked);
// TalkBack and other screen readers say a slider's raw number («۱»); the word beside it («۱۰۰٪», «۰٫۷ خط») is said instead
document.querySelectorAll("input[type=range]").forEach(r => {
  const lab = r.labels && r.labels[0], val = lab && lab.querySelector("output, span");
  if (!val) return;
  const say = () => { const t = val.textContent.trim(); if (t) r.setAttribute("aria-valuetext", t); };
  say();
  new MutationObserver(say).observe(val, { childList: true, characterData: true, subtree: true });
});
$("libSeek")?.addEventListener("input", e => e.target.setAttribute("aria-valuetext", fa(Math.round(e.target.value / 10)) + "٪"));
$("wordGap").oninput = e => setSetting("wordSpacing", Number(e.target.value));
$("allowShotsMac").onchange = e => setSetting("allowScreenshots", e.target.checked);
$("paraGap").oninput = e => setSetting("paraGap", Number(e.target.value));
document.querySelectorAll("input[name=lineFocus]").forEach(r => r.onchange = () => setSetting("lineFocus", Number(r.value)));
document.querySelectorAll("[data-line-focus]").forEach(b => b.onclick = () => setSetting("lineFocus", Number(b.dataset.lineFocus)));
document.querySelectorAll("[data-word-gap]").forEach(b => b.onclick = () => setSetting("wordSpacing", Number(b.dataset.wordGap)));
$("pageWidth").oninput = e => setSetting("pageWidth", Number(e.target.value));
$("pageMargin").oninput = e => setSetting("pageMargin", Number(e.target.value));
for (const k of ["simpleMode", "captionOn", "strongMark"]) $(k).onchange = e => setSetting(k, e.target.checked);
$("centerWord").onchange = e => setSetting("centerWord", e.target.checked);
$("sentenceLines").onchange = e => {
  const position = currentPiece();
  const anchor = position && position.page === S.page
    ? $("textView").querySelector(`p[data-i="${position.p}"]`)
    : [...$("textView").querySelectorAll('p[data-i]')].find(p => p.getBoundingClientRect().bottom > document.querySelector('.bar').getBoundingClientRect().bottom);
  const index = anchor && anchor.dataset.i, y = anchor && anchor.getBoundingClientRect().top;
  setSetting("sentenceLines", e.target.checked);
  if (S.doc && !S.editing) {
    renderText(true);
    requestAnimationFrame(() => {
      const next = index == null ? null : $("textView").querySelector(`p[data-i="${index}"]`);
      if (next) window.scrollBy(0, next.getBoundingClientRect().top - y);
    });
  }
};
$("clickSound").onchange = e => { setSetting("clickSound", e.target.checked); if (e.target.checked) clickTone(true); };

/* ---------------- a sound for every tap (Settings; off unless chosen): a short tick, higher when something is switched on, lower when off ---------------- */
// (its own little sound engine: the reader's is paused and resumed with the reading)
let clickCtx = null;
function clickTone(on) {
  try {
    clickCtx = clickCtx || new (window.AudioContext || window.webkitAudioContext)();
    if (clickCtx.state === "suspended") clickCtx.resume();
    const t = clickCtx.currentTime, o = clickCtx.createOscillator(), g = clickCtx.createGain();
    o.type = "sine"; o.frequency.value = on === true ? 1320 : on === false ? 520 : 880;
    g.gain.setValueAtTime(0.0001, t); g.gain.exponentialRampToValueAtTime(0.18, t + 0.004); g.gain.exponentialRampToValueAtTime(0.0001, t + 0.06);
    o.connect(g); g.connect(clickCtx.destination); o.start(t); o.stop(t + 0.07);
  } catch (e) {}
}
addEventListener("click", e => {
  if (!S.settings || !S.settings.clickSound) return;
  const el = e.target.closest && e.target.closest("button, .btn, input[type=checkbox], input[type=radio], summary, select");
  if (!el || el.disabled) return;
  // (a label's click comes again on its box: that one is the one heard)
  if (el.matches("input[type=checkbox]")) return clickTone(el.checked);
  if (el.matches("input[type=radio]")) return clickTone(true);
  if (el.hasAttribute("aria-pressed") || el.classList.contains("on")) return clickTone(el.classList.contains("on") || el.getAttribute("aria-pressed") === "true");
  clickTone();
}, true);

/* ---------------- finding a setting by a word of its name ---------------- */
// Settings in groups (tabs): one group at a time; a search looks in all of them. What is seldom changed is in the
// last one, «پیشرفته», each part shut until it is wanted.
const SET_TABS = ["voice", "reading", "look", "safe", "more"];
let setTab = "voice";
try { const t = localStorage.getItem("khana-set-tab"); if (SET_TABS.includes(t)) setTab = t; } catch (e) {}
function applySetTabs() {
  const searching = $("setFind").value.trim() !== "";
  document.querySelectorAll("#settings .panel-body > .field").forEach(f => {
    f.classList.toggle("set-off", !searching && (f.dataset.set || "safe") !== setTab);
  });
  $("setTabs").hidden = searching;
  $("setMoreNote").hidden = searching || setTab !== "more";
  document.querySelectorAll("#setTabs button").forEach(b => b.setAttribute("aria-selected", String(b.dataset.tab === setTab)));
}
document.querySelectorAll("#setTabs button").forEach(b => b.onclick = () => {
  setTab = b.dataset.tab;
  try { localStorage.setItem("khana-set-tab", setTab); } catch (e) {}
  applySetTabs();
  document.querySelector("#settings .panel-body").scrollTop = 0;
});
$("setFind").oninput = () => {
  const q = $("setFind").value.trim().replace(/ي/g, "ی").replace(/ك/g, "ک");
  let shown = 0;
  document.querySelectorAll("#settings .panel-body > .field").forEach(f => {
    const words = f.textContent + " " + (f.dataset.find || "");  // (its own words, and others it may be looked for by)
    const hit = !q || words.replace(/\u200c/g, " ").includes(q) || words.includes(q);
    // (not «hidden»: that belongs to the settings a device does not have, which a search must not bring out)
    f.classList.toggle("find-off", !hit); f.classList.toggle("found", !!q && hit);
    if (q && hit) f.querySelectorAll("details").forEach(d => {
      if (d.textContent.replace(/\u200c/g, " ").includes(q) || d.textContent.includes(q)) d.open = true;
    });
    if (hit && !f.hidden) shown++;
  });
  $("setNone").hidden = shown > 0;
  applySetTabs();
};
applySetTabs();
new MutationObserver(() => { if ($("settings").hidden && $("setFind").value) { $("setFind").value = ""; $("setFind").oninput(); } }).observe($("settings"), { attributes: true, attributeFilter: ["hidden"] });
$("persianYeh").onchange = e => setSetting("persianYeh", e.target.checked, true);
$("reversed").onchange = e => setSetting("reversed", e.target.checked, true);
$("bitrate").onchange = e => setSetting("bitrate", +e.target.value);
async function previewVoice(voiceId, btn) {
  const prev = btn ? btn.textContent : "";
  if (btn) { btn.disabled = true; btn.textContent = "…"; }
  const panel = btn && btn.closest(".panel"), wanted = askedSound(panel);
  try {
    const url = await ttsUrl("سلام. من کتاب‌خوان هستم و متن فارسی را برای شما می‌خوانم.", voiceId);
    if (!wanted()) return;
    stopReading(); const a = $("audio"); a.src = url; saying = { panel, stop: () => a.pause() }; await playSound(a);
  } catch (e) { if (wanted()) toast(errorText(e)); } finally { if (btn) { btn.disabled = false; btn.textContent = prev; } }
}
$("preview").onclick = () => previewVoice(S.settings.voice, $("preview"));

function renderVoiceCards(container, closeOnPick) {
  if (!container) return;
  container.textContent = "";
  const groups = VOICE_GROUPS;
  for (const [g, label] of groups) {
    const list = (S.voices || []).filter(v => v.group === g);
    if (!list.length) continue;
    const head = document.createElement("div");
    head.className = "voice-group-title";
    head.textContent = label;
    container.append(head);
    const grid = document.createElement("div");
    grid.className = "voice-grid";
    for (const v of list) {
      const card = document.createElement("div");
      card.className = "voice-card" + (v.id === S.settings.voice ? " active" : "");
      card.dataset.voice = v.id;
      card.setAttribute("role", "radio");
      card.setAttribute("aria-label", v.name + (v.id === SUGGESTED_VOICE ? "، پیشنهادی" : ""));
      card.setAttribute("tabindex", "0");
      card.setAttribute("aria-checked", String(v.id === S.settings.voice));
      // (no numbers and no man/woman text: a card says its name, and which voice is suggested)
      const badge = "♪";
      const hue = v.group === "mine" ? 28 : (list.indexOf(v) * 97 + 170) % 360;
      const sub = v.group === "mine" ? "صدای ضبط‌شده‌ی شما" : (v.id === SUGGESTED_VOICE ? "پیشنهادی" : "");
      card.style.setProperty("--voice-hue", String(hue));
      const iconSvg = `<img class="vc-wave-img" src="./voice-icon.png" alt="">`;
      const metaHtml = `<span class="vc-meta"><span class="vc-name">${esc(v.name)}</span>${sub ? `<span class="vc-sub">${esc(sub)}</span>` : ""}</span>`;
      card.innerHTML = `<span class="vc-ic vc-number" aria-hidden="true">${iconSvg}<span class="vc-num-txt">${badge}</span></span>${metaHtml}<button type="button" class="vc-play" aria-label="شنیدن ${esc(v.name)}">▶</button>`;
      card.querySelector(".vc-play").onclick = ev => {
        ev.stopPropagation();
        previewVoice(v.id, ev.currentTarget);
      };
      const pick = () => {
        selectVoice(v.id, true);
        if (closeOnPick) $("voicePanel").hidden = true;
      };
      card.onclick = pick;
      card.onkeydown = ev => { if (ev.target !== card) return; if (ev.key === "Enter" || ev.key === " ") { ev.preventDefault(); pick(); } };
      grid.append(card);
    }
    container.append(grid);
  }
}

function fillVoices(voices) {
  S.voices = voices;
  const groups = VOICE_GROUPS;
  $("voice").innerHTML = groups.map(([g, label]) => {
    const opts = voices.filter(v => v.group === g).map(v => `<option value="${esc(v.id)}">${esc(v.name)}</option>`).join("");
    return opts ? `<optgroup label="${label}">${opts}</optgroup>` : "";
  }).join("");
  if (!voices.some(v => v.id === S.settings.voice) && voices[0]) S.settings.voice = voices[0].id;
  renderVoiceCards($("voiceCards"), false);
  renderVoiceCards($("voicePanelCards"), true);
  if (typeof renderMultiVoiceExport === "function") renderMultiVoiceExport();
  syncVoiceUI();
  $("myDel").hidden = !voices.some(v => v.id === "mine");
}

const DEFAULT_EXPORT_VOICES = ["seda14", "seda2"];
function exportVoiceIds() {
  const avail = new Set((S.voices || []).map(v => v.id));
  const saved = Array.isArray(S.settings.exportVoices) ? S.settings.exportVoices : DEFAULT_EXPORT_VOICES;
  let picked = [...new Set(saved.filter(id => avail.has(id)))];
  if (picked.length < 2) {
    const fallback = DEFAULT_EXPORT_VOICES.filter(id => avail.has(id));
    picked = fallback.length >= 2 ? fallback : (S.voices || []).slice(0, 2).map(v => v.id);
  }
  return picked;
}
function renderMultiVoiceExport() {
  const cb = $("multiVoiceExport"), box = $("multiVoiceBox"), grid = $("multiVoiceGrid");
  if (!cb || !box || !grid) return;
  const on = !!S.settings.exportMultiVoice;
  cb.checked = on;
  box.hidden = !on || isDocSave();
  const picked = new Set(exportVoiceIds());
  grid.textContent = "";
  for (const v of (S.voices || [])) {
    const btn = document.createElement("button");
    btn.type = "button";
    const active = picked.has(v.id);
    btn.className = "mv-chip" + (active ? " on" : "");
    btn.textContent = (active ? "✓ " : "") + v.name;
    btn.setAttribute("aria-pressed", String(active));
    btn.onclick = () => {
      const cur = exportVoiceIds();
      const idx = cur.indexOf(v.id);
      if (idx >= 0) {
        if (cur.length <= 2) return toast("برای خواندن نوبتی دست‌کم ۲ مدل صدا لازم است.");
        cur.splice(idx, 1);
      } else {
        cur.push(v.id);
      }
      setSetting("exportVoices", cur);
    };
    grid.append(btn);
  }
}
// (one voice, voices by turns, or the characters' own voices: one of the three)
if ($("multiVoiceExport")) $("multiVoiceExport").onchange = e => { if (e.target.checked) S.settings.exportCastVoices = false; setSetting("exportMultiVoice", e.target.checked); };
if ($("castExport")) $("castExport").onchange = e => { if (e.target.checked) S.settings.exportMultiVoice = false; setSetting("exportCastVoices", e.target.checked); };
if ($("multiVoiceDefault")) $("multiVoiceDefault").onclick = () => {
  const avail = new Set((S.voices || []).map(v => v.id));
  const dflt = DEFAULT_EXPORT_VOICES.filter(id => avail.has(id));
  setSetting("exportVoices", dflt.length >= 2 ? dflt : (S.voices || []).slice(0, 2).map(v => v.id));
  const names = exportVoiceIds().map(id => ((S.voices || []).find(v => v.id === id) || {}).name).filter(Boolean);
  toast("صداهای پیشنهادی انتخاب شد: " + names.join("، ") + ".");
};

/* ---------------- my voice ----------------
   Recorded as plain PCM through Web Audio and sent as a WAV file, so it works the same in
   every browser engine; a chosen file (Voice Memos m4a, mp3, wav) is converted on the Mac. */
async function useMyVoice(blob, name) {
  $("myStatus").textContent = "در حال آماده کردن صدای شما…";
  try {
    if (blob.size > 50 * 1024 * 1024) throw new Error("فایل نمونه‌ی صدا خیلی بزرگ است.");
    let uploadBody, uploadName = name;
    if (/Windows/i.test(navigator.userAgent) && !/\.wav$/i.test(name)) {
      const AudioCtx = window.AudioContext || window.webkitAudioContext;
      if (!AudioCtx) throw new Error("در ویندوز فایل صوتی WAV انتخاب کنید.");
      const dc = new AudioCtx();
      try {
        const decoded = await dc.decodeAudioData(await blob.arrayBuffer());
        const ch = decoded.numberOfChannels, len = Math.min(decoded.length, Math.floor(decoded.sampleRate * 120));
        const mono = new Float32Array(len);
        for (let c = 0; c < ch; c++) {
          const d = decoded.getChannelData(c);
          for (let i = 0; i < len; i++) mono[i] += d[i] / ch;
        }
        uploadBody = await wavBlob([mono], decoded.sampleRate).arrayBuffer();
        uploadName = "voice.wav";
      } catch (_) {
        throw new Error("این فایل صوتی باز نشد. یک فایل WAV، M4A یا MP3 انتخاب کنید.");
      } finally {
        dc.close().catch(() => {});
      }
    } else {
      uploadBody = await blob.arrayBuffer();
    }
    const r = await (await api("/api/myvoice?name=" + encodeURIComponent(uploadName), { method: "POST", body: uploadBody })).json();
    const init = await jget("/api/init");
    fillVoices(init.voices);
    bufCache.clear(); clearTtsCache();
    setSetting("voice", "mine"); restartReading();
    $("myStatus").textContent = `صدای شما ذخیره شد (${fa(String(r.seconds).replace(".", "٫"))} ثانیه). حالا «▶ امتحان» را بزنید.`;
    $("preview").click();
  } catch (e) { $("myStatus").textContent = errorText(e); }
}
function wavBlob(chunks, rate) {
  const n = chunks.reduce((a, c) => a + c.length, 0), buf = new DataView(new ArrayBuffer(44 + n * 2));
  const str = (o, t) => [...t].forEach((c, i) => buf.setUint8(o + i, c.charCodeAt(0)));
  str(0, "RIFF"); buf.setUint32(4, 36 + n * 2, true); str(8, "WAVEfmt "); buf.setUint32(16, 16, true);
  buf.setUint16(20, 1, true); buf.setUint16(22, 1, true); buf.setUint32(24, rate, true);
  buf.setUint32(28, rate * 2, true); buf.setUint16(32, 2, true); buf.setUint16(34, 16, true);
  str(36, "data"); buf.setUint32(40, n * 2, true);
  let o = 44;
  for (const c of chunks) for (const x of c) { buf.setInt16(o, Math.max(-1, Math.min(1, x)) * 32767, true); o += 2; }
  return new Blob([buf], { type: "audio/wav" });
}
let rec = null;
const MAX_MY_VOICE_SECS = 45;
async function stopRecording(save) {
  if (!rec) return;
  const r = rec; rec = null;
  clearInterval(r.timer);
  try { r.node.disconnect(); } catch (_) {}
  try { if (r.sink) r.sink.disconnect(); } catch (_) {}
  try { r.src.disconnect(); } catch (_) {}
  r.stream.getTracks().forEach(t => t.stop());
  r.ctx.close().catch(() => {});
  $("recBtn").textContent = "● ضبط صدای من"; $("recTime").hidden = true;
  const zeroChunks = () => { for (const c of r.chunks) c.fill(0); r.chunks.length = 0; };
  if (!save) { zeroChunks(); return; }
  if ((Date.now() - r.t0) < 4000) { zeroChunks(); $("myStatus").textContent = "ضبط خیلی کوتاه بود. دست‌کم ۵ ثانیه صحبت کنید."; return; }
  const blob = wavBlob(r.chunks, r.ctx.sampleRate);
  zeroChunks();
  useMyVoice(blob, "recording.wav");
}
// The microphone, with a sound context for it, asked for once at a time: a second tap while it was still being given opened it twice, and one of
// the two stayed on. null: it is being asked for already, or its window was shut meanwhile. An error: it was refused.
let micAsked = 0;  // (when; after half a minute without an answer it may be asked for again)
async function openMicrophone(panel, audio, options) {
  if (micAsked && Date.now() - micAsked < 30000) return null;
  const mine = micAsked = Date.now();
  try {
    const stream = await navigator.mediaDevices.getUserMedia({ audio }), AC = window.AudioContext || window.webkitAudioContext;
    let ctx;
    try { ctx = new AC(options); } catch (e) { ctx = new AC(); }
    try { await ctx.resume(); } catch (e) {}
    if (mine === micAsked && !panel.hidden) return { stream, ctx };
    stream.getTracks().forEach(t => t.stop()); ctx.close().catch(() => {});
    return null;
  } finally { if (mine === micAsked) micAsked = 0; }
}
$("recBtn").onclick = async () => {
  if (rec) return stopRecording(true);
  stopReading();
  let mic;
  try {
    mic = await openMicrophone($("settings"), { echoCancellation: false, autoGainControl: true, noiseSuppression: true });
  } catch (e) {
    $("myStatus").textContent = "کتاب‌خوان به میکروفون دسترسی ندارد. در تنظیمات دستگاه اجازه‌ی میکروفون را بدهید، یا یک فایل صوتی ضبط‌شده را با «انتخاب فایل صدا» وارد کنید.";
    return;
  }
  if (!mic) return;
  const { stream, ctx } = mic, src = ctx.createMediaStreamSource(stream), node = ctx.createScriptProcessor(4096, 1, 1);
  const sink = ctx.createGain(); sink.gain.value = 0;
  const chunks = [];
  node.onaudioprocess = e => chunks.push(new Float32Array(e.inputBuffer.getChannelData(0)));
  src.connect(node); node.connect(sink); sink.connect(ctx.destination);
  rec = { ctx, src, node, sink, stream, chunks, t0: Date.now() };
  $("recBtn").textContent = "■ پایان ضبط"; $("recTime").hidden = false;
  $("myStatus").textContent = "متن را آرام بخوانید؛ پس از پایان، «■ پایان ضبط» را بزنید (تا ۴۵ ثانیه).";
  const show = () => { const t = Math.floor((Date.now() - rec.t0) / 1000); $("recTime").textContent = "● " + fa(t) + " از " + fa(MAX_MY_VOICE_SECS) + " ثانیه"; if (t >= MAX_MY_VOICE_SECS) stopRecording(true); };
  show(); rec.timer = setInterval(() => rec && show(), 250);
};
// (the window shut, by ×, a touch beside it, Back or Escape: the microphone goes off with it, and nothing is kept)
new MutationObserver(() => { if ($("settings").hidden) stopRecording(false); }).observe($("settings"), { attributes: true, attributeFilter: ["hidden"] });
// (the app left, or its window covered: the same, as with everything else that listens for a moment)
document.addEventListener("visibilitychange", () => { if (document.hidden && rec) { stopRecording(false); $("myStatus").textContent = "ضبط با خروج از برنامه متوقف شد. دوباره تلاش کنید."; } });
$("voiceFile").onchange = e => { const f = e.target.files[0]; e.target.value = ""; if (f) useMyVoice(f, f.name); };
$("forgetAll").onclick = async () => {
  if (!await askConfirm("همه‌ی ویرایش‌ها، صدای شما، تنظیمات، اصلاح‌های تلفظ، کتاب‌های اخیر و فهرست شنیدن از این دستگاه پاک شود؟ اگر قفل برنامه روشن باشد، خاموش هم می‌شود. این کار برگشت ندارد.")) return;
  try {
    stopReading();
    await jpost("/api/forget", {});
    try { localStorage.clear(); } catch (e) {}
    location.reload();
  } catch (e) { toast(errorText(e)); }
};
$("myDel").onclick = async () => {
  if (!await askConfirm("صدای ضبط‌شده‌ی شما پاک شود؟")) return;
  try {
    await jpost("/api/myvoice_delete", {});
    const init = await jget("/api/init");
    S.settings.voice = init.settings.voice; fillVoices(init.voices); applySettings();
    bufCache.clear(); clearTtsCache(); restartReading();
    $("myStatus").textContent = "صدای شما پاک شد.";
  } catch (e) { toast(errorText(e)); }
};

/* ---------------- pronunciation dictionary ---------------- */
function renderLexicon() {
  const lex = S.settings.lexicon || {};
  // (the list is shut until opened, and not there when empty: a long list made the settings busy to look at)
  const n = Object.keys(lex).length;
  $("lexDetails").hidden = !n;
  if ($("lexExport")) $("lexExport").hidden = !n;
  $("lexSummary").textContent = "فهرست اصلاح‌ها (" + fa(n) + ")";
  $("lexList").innerHTML = Object.entries(lex).map(([w, p]) =>
    `<div class="lexrow"><span class="w">${esc(w)} ← <b>${esc(p)}</b></span>` +
    `<button type="button" data-say="${esc(w)}">▶</button><button type="button" data-edit="${esc(w)}">ویرایش</button><button type="button" data-del="${esc(w)}">حذف</button></div>`).join("");
}
let lexGen = 0;
async function saveLexicon(lex) {
  lexGen++;
  S.settings.lexicon = lex; clearTtsCache(); bufCache.clear(); dropOldSpeech(); renderLexicon();
  clearTimeout(saveT);
  S.settings = await jpost("/api/settings", S.settings);
  renderLexicon();
  if (reader.active) restartReading(true, "تلفظ تازه اعمال شد…");
}
// a file name in a right-to-left line: the extension kept whole («متن من.txt», not «txt.متن من»)
// (the ending kept left-to-right after a Persian name; #fileName takes its direction from the name, so «t13.pdf» is not «.pdft13»)
const bookName = n => String(n || "").replace(/\.(pdf|docx?|pptx|epub|rtf|odt|txt|md|html?|fb2|png|jpe?g|webp|gif|bmp|heic)$/i, "") || String(n || "");
const shownName = n => String(n || "").replace(/(\.[A-Za-z0-9]{1,6})$/, "\u2066$1\u2069");
const stripWordPunct = s => String(s || "").trim().replace(/^[«»()\[\]{}،؛:.!?؟"'`\-–—\s]+|[«»()\[\]{}،؛:.!?؟"'`\-–—\s]+$/g, "");
function clearTtsCache() {
  for (const p of ttsCache.values()) {
    Promise.resolve(p).then(u => { if (typeof u === "string" && u.startsWith("blob:")) try { URL.revokeObjectURL(u); } catch (_) {} }).catch(() => {});
  }
  ttsCache.clear();
}
let sayWordUrl = null;
function clearSayWordUrl() {
  if (sayWordUrl) { try { URL.revokeObjectURL(sayWordUrl); } catch (_) {} sayWordUrl = null; }
}
async function sayWord(text, spelling = "", btn = null) {
  const prevLabel = btn ? btn.textContent : "";
  if (btn) { btn.disabled = true; btn.textContent = "در حال آماده‌سازی…"; }
  stopReading();
  const panel = btn && btn.closest(".panel"), wanted = askedSound(panel);
  try {
    ensureAudio();
    const payload = { text, voice: S.settings.voice, speed: S.settings.speed, quick: true };
    if (spelling && spelling.trim()) payload.spelling = spelling.trim();
    const r = await api("/api/tts", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(payload) });
    const buf = await r.arrayBuffer();
    if (!wanted()) return;
    if (buf.byteLength <= 44) return toast("صدایی ساخته نشد.");
    try {
      const ctx = ensureAudio();
      if (ctx.state === "suspended") await ctx.resume();
      const decoded = await ctx.decodeAudioData(buf.slice(0));
      if (!wanted()) return;
      const src = ctx.createBufferSource();
      src.buffer = decoded;
      src.connect(ctx.destination);
      saying = { panel, stop: () => src.stop() };
      src.start();
    } catch (_) {
      clearSayWordUrl();
      const u = URL.createObjectURL(new Blob([buf], { type: "audio/wav" }));
      sayWordUrl = u;
      audio.src = u;
      const done = () => {
        audio.removeEventListener("ended", done);
        audio.removeEventListener("error", done);
        if (sayWordUrl === u) clearSayWordUrl();
      };
      audio.addEventListener("ended", done, { once: true });
      audio.addEventListener("error", done, { once: true });
      saying = { panel, stop: () => { audio.pause(); done(); } };
      await playSound(audio);
    }
  } catch (e) { if (wanted()) toast(errorText(e, "پخش صدا انجام نشد.")); }
  finally { if (btn) { btn.disabled = false; btn.textContent = prevLabel; } }
}
$("lexAdd").onclick = async () => {
  const w = stripWordPunct($("lexWord").value), p = $("lexSay").value.trim();
  if (!w || !p) return toast("کلمه و تلفظ را بنویسید.");
  await saveLexicon({ ...(S.settings.lexicon || {}), [w]: p });
  $("lexWord").value = ""; $("lexSay").value = "";
  toast("تلفظ «" + w + "» ذخیره شد.");
};
$("lexTest").onclick = async () => {
  const w = stripWordPunct($("lexWord").value), p = $("lexSay").value.trim();
  if (!w) return toast("کلمه را بنویسید.");
  await sayWord(w, p, $("lexTest"));
};
$("lexMarks").onclick = () => openPronunciation($("lexWord").value);
$("lexList").addEventListener("click", async e => {
  const say = e.target.closest("[data-say]"), ed = e.target.closest("[data-edit]"), del = e.target.closest("[data-del]");
  if (say) sayWord(say.dataset.say, (S.settings.lexicon || {})[say.dataset.say] || "", say);
  if (ed) openPronunciation(ed.dataset.edit);
  if (del) { const lex = { ...(S.settings.lexicon || {}) }; delete lex[del.dataset.del]; await saveLexicon(lex); }
});
if ($("lexExport")) $("lexExport").onclick = async () => {
  const lex = S.settings.lexicon || {};
  if (!Object.keys(lex).length) return toast("فهرست تلفظ‌ها خالی است.");
  try {
    await jpost("/api/lexicon_export", {});
    toast(isAndroidShell() ? "فهرست تلفظ‌ها آماده شد؛ جای ذخیره را انتخاب کنید." : "فهرست تلفظ‌ها در پوشه‌ی Downloads ذخیره شد.");
  } catch (e) { toast(errorText(e)); }
};
if ($("lexImport") && $("lexImportFile")) {
  $("lexImport").onclick = () => $("lexImportFile").click();
  $("lexImportFile").onchange = async () => {
    const file = $("lexImportFile").files[0];
    $("lexImportFile").value = "";
    if (!file) return;
    if (file.size > 512 * 1024) return toast("فایل فهرست خیلی بزرگ است.");
    try {
      const parsed = JSON.parse(await file.text());
      const raw = parsed && typeof parsed === "object" && !Array.isArray(parsed)
        ? (parsed.lexicon && typeof parsed.lexicon === "object" && !Array.isArray(parsed.lexicon) ? parsed.lexicon : parsed)
        : null;
      if (!raw) throw new Error("قالب فایل درست نیست.");
      const merged = { ...(S.settings.lexicon || {}) };
      let added = 0;
      for (const [k, v] of Object.entries(raw)) {
        if (k === "__proto__" || k === "constructor" || k === "prototype") continue;
        if (typeof k !== "string" || typeof v !== "string") continue;
        const wk = stripWordPunct(k), pv = v.trim();
        if (!wk || !pv || wk.length > 80 || pv.length > 80) continue;
        if (Object.keys(merged).length >= 5000 && !(wk in merged)) break;
        merged[wk] = pv;
        added++;
      }
      if (!added) return toast("کلمه‌ی معتبری در فایل پیدا نشد.");
      await saveLexicon(merged);
      toast(`${fa(added)} اصلاح تلفظ اضافه شد.`);
    } catch (_) { toast("این فایل خوانده نشد. یک فایل JSON درست انتخاب کنید."); }
  };
}
if ($("backupExport") && $("backupImport") && $("backupImportFile") && $("backupPass")) {
  $("backupExport").onclick = async () => {
    const password = $("backupPass").value;
    if (password.trim().length < 8) return toast("رمز پشتیبان باید دست‌کم ۸ نویسه باشد.");
    try {
      const r = await jpost("/api/backup_export", { password });
      $("backupPass").value = "";
      toast(isAndroidShell()
        ? `فایل پشتیبان آماده شد (${fa(r.edits || 0)} پرونده‌ی ویرایش). جای ذخیره را انتخاب کنید.`
        : `فایل پشتیبان در پوشه‌ی Downloads ذخیره شد (${fa(r.edits || 0)} پرونده‌ی ویرایش).`);
    } catch (e) { $("backupPass").value = ""; toast(errorText(e)); }
  };
  $("backupImport").onclick = () => {
    const password = $("backupPass").value;
    if (password.trim().length < 8) return toast("اول رمز فایل پشتیبان را وارد کنید (دست‌کم ۸ نویسه).");
    $("backupImportFile").click();
  };
  $("backupImportFile").onchange = async () => {
    const file = $("backupImportFile").files[0];
    $("backupImportFile").value = "";
    if (!file) return;
    if (file.size > 64 * 1024 * 1024) return toast("فایل پشتیبان خیلی بزرگ است.");
    const password = $("backupPass").value;
    if (password.trim().length < 8) return toast("اول رمز فایل پشتیبان را وارد کنید.");
    try {
      const bytes = new Uint8Array(await file.arrayBuffer());
      let bin = "";
      for (let i = 0; i < bytes.length; i += 0x4000) {
        bin += String.fromCharCode(...bytes.subarray(i, i + 0x4000));
      }
      const r = await jpost("/api/backup_import", { password, dataBase64: btoa(bin) });
      $("backupPass").value = "";
      if (r && r.settings) { S.settings = r.settings; applySettings(); renderLexicon(); }
      toast(`پشتیبان با موفقیت بازیابی شد (${fa(r.edits || 0)} پرونده‌ی ویرایش و نشانه).`);
    } catch (e) { $("backupPass").value = ""; toast(errorText(e, "بازیابی پشتیبان انجام نشد.")); }
  };
  if ($("settings")) {
    new MutationObserver(() => {
      if ($("settings").hidden && $("backupPass")) $("backupPass").value = "";
    }).observe($("settings"), { attributes: true, attributeFilter: ["hidden"] });
  }
}
// select a word in the text -> a button offers to fix how it is read
document.addEventListener("selectionchange", () => {
  const t = stripWordPunct(getSelection().toString());
  const ok = t && t.length <= 35 && !/\s/.test(t) && $("textView").contains(getSelection().anchorNode);
  $("fixWord").hidden = !ok;
  if (ok) {
    // (while the text is being edited the button changes the word in the whole book; otherwise it fixes how the word is said)
    $("fixWord").textContent = S.editing ? `اصلاح «${t}»` : `اصلاح تلفظ «${t}»`;
    $("fixWord").dataset.word = t;
  }
});
$("fixWord").onclick = () => {
  $("fixWord").hidden = true;
  const word = $("fixWord").dataset.word;
  try { const sel = getSelection(); if (sel) sel.removeAllRanges(); } catch (e) {}
  if (S.editing) return openWordEditor(word);
  openPronunciation(word);
};

// Separate letter selection avoids opening the tablet keyboard just to add vowel marks,
// while #pronText also lets the user type Persian marks, simpler Persian, or Finglish (e.g. boresh).
const pronunciation = { word: "", letters: [], selected: -1, generation: 0, customText: "", resume: null, resumeOnCancel: false };
function markedLetters(word) {
  const letters = [];
  for (const c of String(word).replace(/[\u200d\ufeffـ]/g, "")) {
    if (/\p{M}/u.test(c) && letters.length) letters[letters.length - 1] += c;
    else letters.push(c);
  }
  return letters;
}
function markLetter(letter, mark) {
  if (!mark) return letter.replace(/[\u064b-\u0655\u0670]/g, "");
  if (mark === "ّ") return letter.includes(mark) ? letter.replace(/ّ/g, "") : letter.replace(/ْ/g, "") + mark;
  return letter.replace(mark === "ْ" ? /[\u064b-\u0655\u0670]/g : /[\u064b-\u0650\u0652-\u0655\u0670]/g, "") + mark;
}
function currentPronSpelling() {
  const typed = $("pronText") ? $("pronText").value.trim() : "";
  return typed || pronunciation.letters.join("");
}
function renderPronunciation(syncInput = true) {
  const box = $("pronLetters"); box.replaceChildren();
  pronunciation.letters.forEach((letter, i) => {
    const selectable = /\p{Script=Arabic}/u.test(letter) && /\p{L}/u.test(letter);
    const b = document.createElement(selectable ? "button" : "span");
    b.textContent = letter;
    if (selectable) {
      b.type = "button"; b.dataset.letter = i;
      b.setAttribute("aria-label", "حرف " + letter);
      b.setAttribute("aria-pressed", String(i === pronunciation.selected));
    }
    box.appendChild(b);
  });
  const joined = pronunciation.letters.join("");
  if (syncInput && $("pronText")) $("pronText").value = joined;
  $("pronPreview").textContent = currentPronSpelling();
  $("pronMarks").querySelectorAll("button").forEach(b => b.disabled = pronunciation.selected < 0);
  $("pronSave").disabled = !currentPronSpelling();
}
function openPronunciation(word) {
  word = stripWordPunct(word);
  if (!word || word.length > 80) return toast("یک کلمه را انتخاب کنید.");
  try { const sel = getSelection(); if (sel) sel.removeAllRanges(); } catch (e) {}
  if (reader.active && !reader.paused) {
    const pos = currentPiece();
    pronunciation.resume = pos && pos.page === S.page ? { doc: S.doc && S.doc.id, page: pos.page, para: pos.p, start: pos.start || 0 } : null;
    pronunciation.resumeOnCancel = !!pronunciation.resume;
  } else {
    pronunciation.resume = null;
    pronunciation.resumeOnCancel = false;
  }
  stopReading();
  const normWord = word.replace(/[يى]/g, "ی").replace(/ك/g, "ک").replace(/\u0640/g, "");
  pronunciation.generation++;
  pronunciation.word = normWord;
  const saved = (S.settings.lexicon || {})[normWord] || (S.settings.lexicon || {})[word] || "";
  const initial = saved || normWord;
  pronunciation.letters = markedLetters(/\p{Script=Arabic}/u.test(initial) ? initial : normWord);
  pronunciation.selected = pronunciation.letters.findIndex(c => /\p{Script=Arabic}/u.test(c) && /\p{L}/u.test(c));
  $("pronTitle").textContent = "اصلاح تلفظ «" + normWord + "»";
  if ($("pronLookup")) { $("pronLookup").hidden = true; $("pronLookup").textContent = ""; }
  if ($("pronText")) $("pronText").value = initial;
  if ($("pronReset")) $("pronReset").hidden = !saved;
  renderPronunciation(false);
  openPanel("pronPanel");
  const lang = (S.doc && S.doc.lang) || "en";
  jget(`/api/lookup?word=${encodeURIComponent(normWord)}&lang=${encodeURIComponent(lang)}`).then(r => {
    if (!$("pronLookup") || pronunciation.word !== normWord || !r) return;
    const parts = [];
    if (r.inDict && r.readable) parts.push("تلفظ واژه‌نامه: " + r.readable);
    if (r.translation) parts.push("ترجمه‌ی آفلاین: " + r.translation);
    if (parts.length) { $("pronLookup").textContent = parts.join(" · "); $("pronLookup").hidden = false; }
  }).catch(() => {});
  if ($("pronMicStatus")) { $("pronMicStatus").hidden = true; $("pronMicStatus").textContent = ""; }
  if ($("pronMicUse")) $("pronMicUse").hidden = true;
  // the microphone can tell the short vowels by matching the app's voices saying each version: make them now
  if ($("pronMic") && !$("pronMic").hidden) api("/api/vowel_prep", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ word: normWord }) }).catch(() => {});
  const first = $("pronLetters").querySelector('button[aria-pressed="true"]');
  if (first) first.focus({ preventScroll: true });
}
async function resumeAfterPronunciation(reason = "ادامه‌ی خواندن…") {
  const resume = pronunciation.resume;
  pronunciation.resume = null;
  pronunciation.resumeOnCancel = false;
  if (!resume || !S.doc || S.doc.id !== resume.doc || !Number.isInteger(resume.para)) return;
  if (resume.page !== S.page) await loadPage(resume.page);
  if (S.doc && S.doc.id === resume.doc && S.page === resume.page && S.paras.length) await readFrom(Math.min(resume.para, S.paras.length - 1), resume.start, {
    reason, readAhead: "now"
  });
}
// (however the window is shut: the word's vowel versions are no longer made, and a reading that waited for it goes on where it was)
new MutationObserver(() => {
  if (!$("pronPanel").hidden) return;
  if (pronunciation.resumeOnCancel && !document.body.classList.contains("locked")) resumeAfterPronunciation();
  if ($("pronMic") && !$("pronMic").hidden) api("/api/vowel_prep", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ word: "" }) }).catch(() => {});
}).observe($("pronPanel"), { attributes: true, attributeFilter: ["hidden"] });
if ($("pronMic")) $("pronMic").onclick = async () => {
  const button = $("pronMic"), status = $("pronMicStatus");
  // The dictionary can open this panel without an active book.
  if (!navigator.mediaDevices || voiceBusy) return;
  const gen = pronunciation.generation;
  voiceBusy = true; button.disabled = true; status.hidden = false; status.textContent = "گوش می‌دهم…";
  try {
    if ($("pronMicUse")) $("pronMicUse").hidden = true;
    const result = await listenOnce(12000, "free", 1.35, {
      quiet: true, over: () => gen !== pronunciation.generation || $("pronPanel").hidden,
      query: "&word=" + encodeURIComponent(pronunciation.word),
      sending: () => { if (gen === pronunciation.generation && !$("pronPanel").hidden) status.textContent = "می‌سنجم چه گفتید…"; },
    });
    if (gen !== pronunciation.generation || $("pronPanel").hidden || document.body.classList.contains("locked")) return;
    // A lone «و» before or after one word is the recognizer hearing a breath or a click («و ملک», «ظرف و»)
    let words = clean(result.text).split(/\s+/).filter(Boolean);
    while (words.length > 1 && words[0] === "و") words.shift();
    while (words.length > 1 && words[words.length - 1] === "و") words.pop();
    const transcript = words.join(" ");
    if (!transcript && !(result.vowels && result.vowels.spelling)) { status.textContent = "گفتاری تشخیص داده نشد؛ دوباره بگویید یا تلفظ را بنویسید."; return; }
    // The recognizer writes letters only, never اَ اِ اُ: hearing the same word changes nothing, and must not erase the
    // marks already chosen
    const letters = s => s.replace(/[ً-ٰٕ‌\s]/g, "").replace(/ي/g, "ی").replace(/ك/g, "ک");
    // The same word: the app matched the recording against its voices saying each vowel version
    const v = result.vowels;
    const ltr = t => "\u2066" + t + "\u2069";
    if (v && v.silent) {
      status.textContent = "صدایی شنیده نشد؛ نزدیک‌تر به میکروفون و واضح‌تر بگویید.";
      return;
    }
    if (v && v.only) {
      status.textContent = "این کلمه تنها یک خوانش کوتاه دارد؛ در صورت نیاز با حرکت یا فینگلیش اصلاح کنید.";
      return;
    }
    if (v && v.spelling) {
      const heard = `«${v.spelling}» (${ltr(v.sounds)})`;
      if (v.level === "sure" && v.same) {
        status.textContent = `شنیدم ${heard}؛ همان‌طور که کتاب‌خوان می‌خواند. اگر جور دیگری باید خوانده شود، روی حرف بزنید و حرکتش را انتخاب کنید.`;
      } else if (v.level === "sure") {
        $("pronText").value = v.spelling;
        $("pronText").dispatchEvent(new Event("input", { bubbles: true }));
        status.textContent = `شنیدم ${heard} و حرکت‌ها را گذاشتم. «شنیدن» را بزنید تا مطمئن شوید، سپس ذخیره کنید.`;
      } else if (v.level === "guess") {
        status.textContent = v.same
          ? `به نظرم ${heard} گفتید، همان‌طور که کتاب‌خوان می‌خواند، اما مطمئن نیستم.`
          : `به نظرم ${heard} گفتید، اما مطمئن نیستم. اگر درست است «همین را بگذار» را بزنید؛ وگرنه دوباره و شمرده بگویید، یا روی حرف بزنید و حرکتش را انتخاب کنید.`;
        if ($("pronMicUse")) { $("pronMicUse").hidden = v.same; $("pronMicUse").dataset.spelling = v.spelling; }
      } else {
        status.textContent = "صداهای کوتاه (اَ، اِ، اُ) را نتوانستم با اطمینان تشخیص بدهم. یک بار دیگر آرام و شمرده بگویید، یا روی حرف بزنید و حرکتش را انتخاب کنید.";
      }
      return;
    }
    if (letters(transcript) === letters(pronunciation.word) || letters(transcript) === letters($("pronText").value)) {
      status.textContent = `«${transcript}» را شنیدم، همان کلمه. تشخیص گفتار صداهای کوتاه (اَ، اِ، اُ) را نمی‌نویسد؛ روی حرف بزنید و حرکتش را انتخاب کنید، یا تلفظ را فینگلیش بنویسید.`;
      return;
    }
    $("pronText").value = transcript;
    $("pronText").dispatchEvent(new Event("input", { bubbles: true }));
    status.textContent = "متن تشخیص‌داده‌شده را بررسی کنید؛ واکه‌ی کوتاه را با حرکت اصلاح کنید، سپس «شنیدن» را بزنید.";
  } catch (e) {
    status.textContent = e && (e.name === "NotAllowedError" || e.name === "SecurityError")
      ? "اجازه‌ی میکروفون داده نشده است." : errorText(e, "تشخیص گفتار انجام نشد.");
  } finally { voiceBusy = false; button.disabled = false; }
};
if ($("pronMicUse")) $("pronMicUse").onclick = () => {
  const sp = $("pronMicUse").dataset.spelling;
  if (!sp) return;
  $("pronText").value = sp;
  $("pronText").dispatchEvent(new Event("input", { bubbles: true }));
  $("pronMicUse").hidden = true;
  $("pronMicStatus").textContent = `حرکت‌های «${sp}» را گذاشتم. «شنیدن» را بزنید تا مطمئن شوید، سپس ذخیره کنید.`;
};
if ($("pronText")) {
  $("pronText").oninput = () => {
    const val = $("pronText").value.trim();
    if (/\p{Script=Arabic}/u.test(val)) {
      pronunciation.letters = markedLetters(val);
      if (pronunciation.selected >= pronunciation.letters.length) {
        pronunciation.selected = pronunciation.letters.findIndex(c => /\p{Script=Arabic}/u.test(c) && /\p{L}/u.test(c));
      }
      renderPronunciation(false);
    } else {
      $("pronPreview").textContent = val || pronunciation.word;
      $("pronSave").disabled = !val;
    }
  };
}
$("pronLetters").onclick = e => {
  const b = e.target.closest("button[data-letter]");
  if (!b) return;
  pronunciation.selected = Number(b.dataset.letter);
  renderPronunciation(false);
  $("pronLetters").querySelector(`button[data-letter="${pronunciation.selected}"]`).focus({ preventScroll: true });
};
$("pronMarks").onclick = e => {
  const b = e.target.closest("button[data-mark]");
  if (!b || pronunciation.selected < 0) return;
  const i = pronunciation.selected;
  pronunciation.letters[i] = markLetter(pronunciation.letters[i], b.dataset.mark);
  renderPronunciation(true);
};
if ($("pronReset")) $("pronReset").onclick = async () => {
  const word = pronunciation.word;
  if (!word) return;
  const lex = { ...(S.settings.lexicon || {}) };
  delete lex[word];
  await saveLexicon(lex);
  pronunciation.resumeOnCancel = false;
  $("pronPanel").hidden = true;
  toast("اصلاح تلفظ «" + word + "» حذف شد.");
  await resumeAfterPronunciation();
};
if ($("pronEzafe")) $("pronEzafe").onclick = () => {
  let spelling = currentPronSpelling().trim();
  if (!spelling) return toast("اول تلفظ را بنویسید یا حرکت انتخاب کنید.");
  if (/\p{Script=Arabic}/u.test(spelling)) {
    const trimmed = spelling.replace(/[\u064b-\u0650\u0652-\u0655\u0670]+$/u, "");
    const last = trimmed.slice(-1);
    const bare = trimmed.replace(/[\u064b-\u0655\u0670\u200c]/gu, "");
    const consonantHeh = /(?:[آاو]ه|^(?:ده|مه|زره|وجه|فقه|بده|شبه|فربه|متوجه|موجه|مرفه|منزه|شبیه|فقیه|وجیه|توجیه|تشبیه|تنبیه))$/u.test(bare);
    if (last === "ه" && consonantHeh) spelling = trimmed + "\u0650";
    else if (last === "ۀ") spelling = trimmed;
    else if (last === "ه" || last === "ة") spelling = trimmed + "\u0654";
    else if (last === "ا" || last === "آ" || last === "و") spelling = trimmed + "ی\u0650";
    else spelling = trimmed + "\u0650";
  } else {
    spelling = /[aeiou]$/i.test(spelling) ? spelling + "ye" : spelling + "e";
  }
  $("pronText").value = spelling;
  $("pronText").dispatchEvent(new Event("input", { bubbles: true }));
};
$("pronListen").onclick = () => {
  const sp = currentPronSpelling().trim();
  const hasSaved = !!(S.settings.lexicon || {})[pronunciation.word];
  const override = (!sp || (sp === pronunciation.word && !hasSaved)) ? "" : sp;
  sayWord(pronunciation.word, override, $("pronListen"));
};
$("pronSave").onclick = async () => {
  const word = pronunciation.word, spelling = currentPronSpelling();
  if (!word || !spelling) return toast("تلفظ درست را وارد کنید.");
  const generation = pronunciation.generation;
  $("pronSave").disabled = true;
  try {
    await saveLexicon({ ...(S.settings.lexicon || {}), [word]: spelling });
    if ($("lexWord") && stripWordPunct($("lexWord").value) === word) { $("lexWord").value = ""; $("lexSay").value = ""; }
    if (generation === pronunciation.generation) { pronunciation.resumeOnCancel = false; $("pronPanel").hidden = true; }
    toast("تلفظ «" + word + "» ذخیره شد.");
    if (generation === pronunciation.generation) await resumeAfterPronunciation("تلفظ ذخیره شد؛ ادامه‌ی خواندن…");
  } catch (e) { toast(errorText(e)); }
  finally { if (generation === pronunciation.generation) $("pronSave").disabled = !currentPronSpelling(); }
};

/* ---------------- panels ---------------- */
// A window over the page, usable without seeing it: the focus goes into it, Tab stays inside it, and when it closes the
// focus returns to the button that opened it (a screen reader would otherwise be left at the top of the page).
const panelOpener = new Map();
const panelStack = [], modalInert = new Map();
// Release the start-page illustration while reading, typing, in a panel, or backgrounded.
function syncWelcomeMedia() {
  const suspend = !!S.doc || S.opening || exportStarting || job?.status === "running" ||
    document.hidden || !!document.querySelector(".panel:not([hidden])") || document.body.classList.contains("locked");
  document.body.classList.toggle("art-suspended", suspend);
  const imgs = document.querySelectorAll(".welcome-artwork");
  for (const img of imgs) {
    if (suspend) {
      const cur = img.getAttribute("src");
      if (cur) { img.dataset.src = cur; img.removeAttribute("src"); }
    } else if (!img.getAttribute("src") && img.dataset.src) {
      img.setAttribute("src", img.dataset.src);
    }
  }
}
document.addEventListener("visibilitychange", syncWelcomeMedia);
function syncModalState() {
  if (document.body.classList.contains("locked")) {
    panelStack.length = 0;
    modalInert.clear();
    // Keep confirmation dialogs (e.g. forgot-password factory reset) clickable above #lockScreen.
    const confirmTop = [...document.body.children].findLast(e => e.classList.contains("confirm-back"));
    const activeEl = confirmTop || $("lockScreen");
    for (const el of document.body.children) el.inert = el !== activeEl && el.tagName !== "SCRIPT";
    syncWelcomeMedia();
    return;
  }
  const visible = [...document.querySelectorAll(".panel:not([hidden])")];
  for (const p of visible) if (!panelStack.includes(p)) panelStack.push(p);
  for (let i = panelStack.length - 1; i >= 0; i--) if (panelStack[i].hidden) panelStack.splice(i, 1);
  // (a question lies over everything, the open shelf under any window)
  const shelf = $("shelfView"), top = [...document.body.children].findLast(e => e.classList.contains("confirm-back")) || panelStack[panelStack.length - 1] || (shelf && !shelf.hidden && shelf.parentElement === document.body ? shelf : null);
  for (const el of document.body.children) {
    if (top) {
      if (!modalInert.has(el)) modalInert.set(el, el.inert);
      const live = el.id === "srLive" || el.getAttribute("role") === "status" || el.getAttribute("role") === "alert";
      el.inert = el !== top && !live && el.tagName !== "SCRIPT";
    } else if (modalInert.has(el)) {
      el.inert = modalInert.get(el);
    }
  }
  if (!top) modalInert.clear();
  panelStack.forEach((p, i) => p.style.zIndex = String(70 + i));
  syncWelcomeMedia();
}
function openPanel(id) {
  if (document.body.classList.contains("locked")) return;
  // a message from before this window must not lie over its buttons (one said with the opening stays, and one to be touched)
  const old = $("toast");
  if ($(id).hidden && !old.classList.contains("clickable") && performance.now() - old.dataset.at > 300) old.hidden = true;
  if ($(id).hidden) panelOpener.set(id, document.activeElement?.closest?.(".more-tools,.top-book-tools")?.querySelector("summary") || document.activeElement);
  $(id).hidden = false;
  const at = panelStack.indexOf($(id));
  if (at >= 0) panelStack.splice(at, 1);
  panelStack.push($(id));
  syncModalState();
  addListenButtons($(id));
  // (the close button, not «گوش دادن» beside it, is where a window starts)
  $(id).querySelector("button:not(.listen-set),select,input")?.focus();
}
// said by a screen reader, shown nowhere
function announce(msg) { sayUi(String(msg), { after: true }); const n = $("srLive"); n.textContent = ""; setTimeout(() => { n.textContent = msg; }, 50); }
document.querySelectorAll(".panel").forEach(p => {
  new MutationObserver(() => {
    syncModalState();
    if (!p.hidden) return;
    if (listeningButton && p.contains(listeningButton)) { stopUiSpeech(); markListening(null); }
    if (saying && saying.panel === p) hush();
    const back = panelOpener.get(p.id);
    panelOpener.delete(p.id);
    if (document.body.classList.contains("locked")) return;
    if (back && back.isConnected && !back.disabled && (document.activeElement === document.body || p.contains(document.activeElement))) back.focus({ preventScroll: true });
  }).observe(p, { attributes: true, attributeFilter: ["hidden"] });
  p.addEventListener("keydown", e => {
    if (e.key !== "Tab") return;
    const f = [...p.querySelectorAll("button, select, input, textarea, summary, [tabindex]")].filter(x => !x.disabled && x.tabIndex >= 0 && x.offsetParent !== null);
    if (!f.length) return;
    const first = f[0], last = f[f.length - 1];
    if (e.shiftKey && document.activeElement === first) { e.preventDefault(); last.focus(); }
    else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first.focus(); }
  });
});
document.querySelectorAll(".panel").forEach(p => {
  p.addEventListener("click", e => { if (e.target === p || e.target.hasAttribute("data-close")) p.hidden = true; });
});
addEventListener("keydown", e => {
  if (e.key === "Escape" && !e.defaultPrevented) {
    const top = panelStack[panelStack.length - 1];
    if (top) { e.preventDefault(); top.hidden = true; }
  }
});
$("settingsBtn").onclick = () => openPanel("settings");
// the voice picker's «ساخت صدای من»: closes the picker and opens the recording part of the settings
$("vpMakeVoice").onclick = () => {
  $("voicePanel").hidden = true;
  setTab = "voice";
  try { localStorage.setItem("khana-set-tab", setTab); } catch (e) {}
  $("setFind").value = "";
  applySetTabs();
  openPanel("settings");
  const box = $("recBtn").closest("details");
  if (box) box.open = true;
  setTimeout(() => { $("recBtn").scrollIntoView({ block: "center" }); $("recBtn").focus({ preventScroll: true }); }, 150);
};
// (the menu item opens the low-vision panel; the «Aa» button at the top stays the one-tap switch)
$("visionBtn").onclick = () => openPanel("visionPanel");

/* ---------------- read together: a quieter guide voice, and the reader's own voice a moment late ---------------- */
const together = { cur: null, fadeTimer: 0, readSecs: 0, daf: null };
// (kept in the app's settings: the Android page has no storage of its own)
function togetherPrefs() {
  const s = (S && S.settings) || {}, n = (v, d) => Number.isFinite(v) ? v : d;
  return { on: !!s.together, volume: n(s.togetherVolume, 0.35), fade: !!s.togetherFade, delay: n(s.dafDelay, 75) };
}
function saveTogether(p) {
  Object.assign(S.settings, { together: p.on, togetherVolume: p.volume, togetherFade: p.fade, dafDelay: p.delay });
  keepSettings();
}
function guideVolume() {
  const p = togetherPrefs();
  if (!p.on) return 1;
  return together.cur == null ? p.volume : together.cur;
}
function applyGuideVolume() {
  const v = guideVolume();
  if (readGain) readGain.gain.value = v * sleepTimer.fade;
  $("togetherBtn").classList.toggle("on", togetherPrefs().on);
}
function syncTogether() {
  const p = togetherPrefs();
  $("togetherOn").checked = p.on;
  $("togetherVol").value = String(Math.round(p.volume * 100));
  $("togetherVolOut").textContent = fa(Math.round((together.cur ?? p.volume) * 100)) + "٪";
  $("togetherFade").checked = p.fade;
  $("dafDelay").value = String(p.delay);
  $("dafDelayOut").textContent = fa(p.delay) + " میلی‌ثانیه";
}
$("togetherBtn").onclick = () => { $("moreTools").open = false; syncTogether(); openPanel("togetherPanel"); };
$("togetherOn").onchange = () => { const p = togetherPrefs(); p.on = $("togetherOn").checked; together.cur = null; together.readSecs = 0; saveTogether(p); applyGuideVolume(); syncTogether(); announce(p.on ? "همخوانی روشن شد." : "همخوانی خاموش شد."); };
$("togetherVol").oninput = () => { const p = togetherPrefs(); p.volume = Number($("togetherVol").value) / 100; together.cur = null; together.readSecs = 0; saveTogether(p); applyGuideVolume(); syncTogether(); };
$("togetherFade").onchange = () => { const p = togetherPrefs(); p.fade = $("togetherFade").checked; together.cur = null; together.readSecs = 0; saveTogether(p); applyGuideVolume(); syncTogether(); };
// fading: each minute of reading the guide is a little quieter, down to a whisper
together.fadeTimer = setInterval(() => {
  const p = togetherPrefs();
  if (!p.on || !p.fade || !reader.active || reader.paused) return;
  together.readSecs += 5;
  if (together.readSecs % 60 === 0) {
    together.cur = Math.max(0.05, (together.cur ?? p.volume) * 0.85);
    applyGuideVolume();
    if (!$("togetherPanel").hidden) syncTogether();
  }
}, 5000);
// delayed own voice (DAF): microphone -> delay -> headphones; the device's own lag counts toward the delay
function dafStop() {
  const d = together.daf; together.daf = null;
  if (d) { try { d.stream.getTracks().forEach(t => t.stop()); } catch (e) {} try { d.ctx.close(); } catch (e) {} }
  $("dafBtn").setAttribute("aria-pressed", "false"); $("dafBtn").textContent = "🎧 شروع شنیدنِ صدای خودم";
}
function dafSetDelay() {
  const d = together.daf; if (!d) return;
  const want = togetherPrefs().delay / 1000, own = (d.ctx.baseLatency || 0) + (d.ctx.outputLatency || 0);
  d.delay.delayTime.value = Math.max(0, want - own);
  $("dafStatus").textContent = own > want
    ? `این دستگاه خودش حدود ${fa(Math.round(own * 1000))} میلی‌ثانیه تأخیر دارد؛ کمتر از آن نمی‌شود.`
    : "صدای خودتان را در هدفون می‌شنوید. برای پایان، دوباره دکمه را بزنید.";
}
$("dafBtn").onclick = async () => {
  if (together.daf) { dafStop(); $("dafStatus").textContent = ""; return; }
  let mic;
  try { mic = await openMicrophone($("togetherPanel"), { echoCancellation: false, noiseSuppression: false, autoGainControl: false, latency: 0 }, { latencyHint: "interactive" }); }
  catch (e) { $("dafStatus").textContent = "به میکروفون دسترسی نیست. در تنظیمات دستگاه اجازه‌ی میکروفون را بدهید."; return; }
  if (!mic) return;
  const { stream, ctx } = mic, delay = ctx.createDelay(1), gain = ctx.createGain(); gain.gain.value = 0.9;
  ctx.createMediaStreamSource(stream).connect(delay); delay.connect(gain); gain.connect(ctx.destination);
  together.daf = { ctx, stream, delay };
  $("dafBtn").setAttribute("aria-pressed", "true"); $("dafBtn").textContent = "■ پایان شنیدنِ صدای خودم";
  dafSetDelay();
};
$("dafDelay").oninput = () => { const p = togetherPrefs(); p.delay = Number($("dafDelay").value); saveTogether(p); syncTogether(); dafSetDelay(); };
// (the microphone is never left listening out of sight)
document.addEventListener("visibilitychange", () => { if (document.hidden && together.daf) { dafStop(); $("dafStatus").textContent = "شنیدنِ صدای خودم، با رفتن از برنامه، تمام شد."; } });
if ($("togetherPanel")) new MutationObserver(() => { if ($("togetherPanel").hidden && together.daf) dafStop(); }).observe($("togetherPanel"), { attributes: true, attributeFilter: ["hidden"] });

/* ---------------- voice practice: how loud and how high the reader's voice is ---------------- */
// Pitch by YIN (de Cheveigné & Kawahara 2002) on ~40 ms of sound; loudness as dB of the microphone's full scale.
// The microphone's own gain control is off here, or every voice would come out equally loud.
const vm = { on: false, ctx: null, stream: null, an: null, timer: 0, hist: [], floor: -60, voiced: [], t0: 0 };
const VM_SECS = 10, VM_STEP = 50, VM_LO = 60, VM_HI = 500;
function vmTargetDb() { const t = Number(S && S.settings && S.settings.voiceTarget); return Number.isFinite(t) && t < 0 && t > -60 ? t : -26; }
function vmPitch(x, sr) {
  const half = Math.floor(x.length / 2), minTau = Math.floor(sr / VM_HI), maxTau = Math.min(half - 1, Math.ceil(sr / VM_LO));
  const d = new Float32Array(maxTau + 2);
  for (let tau = 1; tau <= maxTau + 1; tau++) { let s = 0; for (let i = 0; i < half; i++) { const v = x[i] - x[i + tau]; s += v * v; } d[tau] = s; }
  let run = 0; d[0] = 1;
  for (let tau = 1; tau <= maxTau + 1; tau++) { run += d[tau]; d[tau] = run > 0 ? d[tau] * tau / run : 1; }
  for (let tau = minTau; tau <= maxTau; tau++) {
    if (d[tau] < 0.15) {
      while (tau < maxTau && d[tau + 1] < d[tau]) tau++;
      const a = d[tau - 1], b = d[tau], c = d[tau + 1], den = a - 2 * b + c;
      return sr / (den ? tau + 0.5 * (a - c) / den : tau);
    }
  }
  return 0;
}
// (0..100 on the bar: -60 dB .. 0 dB)
const vmPct = db => Math.max(0, Math.min(100, (db + 60) / 60 * 100));
function vmDraw() {
  const cv = $("vmGraph"), g = cv.getContext("2d"), w = cv.width, h = cv.height, css = getComputedStyle(document.body);
  const ink = css.getPropertyValue("--ink").trim() || "#000", acc = css.getPropertyValue("--lapis").trim() || "#a00", turq = css.getPropertyValue("--turq").trim() || "#088";
  g.clearRect(0, 0, w, h);
  const now = performance.now(), band = h * 0.22, top = h - band;
  const yOf = f => top - (Math.log(f / VM_LO) / Math.log(VM_HI / VM_LO)) * (top - 8);
  g.globalAlpha = 0.25; g.strokeStyle = ink; g.lineWidth = 1;
  for (const f of [100, 200, 300]) { const y = yOf(f); g.beginPath(); g.moveTo(0, y); g.lineTo(w, y); g.stroke(); }
  g.globalAlpha = 1; g.fillStyle = ink; g.font = "16px sans-serif";
  g.textAlign = "right";
  for (const f of [100, 200, 300]) g.fillText(fa(f), w - 4, yOf(f) - 3);
  const ty = h - band * vmPct(vmTargetDb()) / 100;
  g.setLineDash([6, 5]); g.strokeStyle = ink; g.beginPath(); g.moveTo(0, ty); g.lineTo(w, ty); g.stroke(); g.setLineDash([]);
  for (const p of vm.hist) {
    // (the newest on the left: time runs the way Persian reads)
    const x = (now - p.t) / (VM_SECS * 1000) * w;
    if (x > w) continue;
    g.fillStyle = turq; const bh = band * vmPct(p.db) / 100; g.globalAlpha = 0.55; g.fillRect(x - 2, h - bh, 4, bh); g.globalAlpha = 1;
    if (p.f) { g.fillStyle = acc; g.beginPath(); g.arc(x, yOf(p.f), 4, 0, 2 * Math.PI); g.fill(); }
  }
}
function vmTick() {
  if (!vm.on) return;
  const an = vm.an, raw = new Float32Array(an.fftSize);
  an.getFloatTimeDomainData(raw);
  let sr = vm.ctx.sampleRate, x = raw;
  if (sr > 30000) { x = new Float32Array(raw.length >> 1); for (let i = 0; i < x.length; i++) x[i] = (raw[2 * i] + raw[2 * i + 1]) / 2; sr /= 2; }
  let e = 0; for (let i = 0; i < raw.length; i++) e += raw[i] * raw[i];
  const db = Math.max(-80, 10 * Math.log10(e / raw.length + 1e-12));
  // the room's own sound: followed down at once, up only slowly
  vm.floor = db < vm.floor ? db : vm.floor + 0.02;
  const voice = db > Math.max(vm.floor + 10, -58);
  const f = voice ? vmPitch(x, sr) : 0;
  const now = performance.now();
  // (real time between looks: timers bunch up when the device is busy)
  const dt = Math.min(200, now - (vm.last || now)); vm.last = now;
  vm.hist.push({ t: now, db, f });
  while (vm.hist.length && now - vm.hist[0].t > VM_SECS * 1000) vm.hist.shift();
  if (voice) vm.voiced.push({ db, f, dt });
  const tgt = vmTargetDb(), fill = $("vmLoudFill");
  fill.style.width = vmPct(db) + "%";
  $("vmLoud").setAttribute("aria-valuenow", String(Math.round(vmPct(db))));
  const zone = !voice ? "" : db < tgt - 6 ? "low" : db > tgt + 6 ? "high" : "ok";
  fill.classList.toggle("low", zone === "low"); fill.classList.toggle("high", zone === "high");
  $("vmLoudWord").textContent = !voice ? "ساکت" : zone === "low" ? "آهسته‌تر از هدف — بلندتر" : zone === "high" ? "بلندتر از هدف" : "خوب، در اندازه‌ی هدف";
  if (f) $("vmPitch").textContent = fa(Math.round(f)) + " هرتز";
  else if (!voice) $("vmPitch").textContent = "—";
  $("vmTarget").disabled = vm.voiced.length < 10;
  vmDraw();
}
function vmSummary() {
  const v = vm.voiced, secs = v.reduce((n, p) => n + p.dt, 0) / 1000;
  if (secs < 1) return "صدایی شنیده نشد. نزدیک‌تر به دستگاه حرف بزنید.";
  const fs = v.map(p => p.f).filter(Boolean).sort((a, b) => a - b), q = k => fs[Math.min(fs.length - 1, Math.floor(k * fs.length))];
  const tgt = vmTargetDb(), inGoal = v.filter(p => Math.abs(p.db - tgt) <= 6).length, louder = v.filter(p => p.db > tgt + 6).length;
  let out = `${fa(Math.round(secs))} ثانیه صدا. `;
  if (fs.length >= 10) out += q(0.9) - q(0.1) < 8
    ? `زیر و بمیِ صدایتان تقریباً یکنواخت، حدود ${fa(Math.round(q(0.5)))} هرتز بود. `
    : `زیر و بمیِ میانه‌ی صدایتان ${fa(Math.round(q(0.5)))} هرتز بود، بیشترِ وقت میان ${fa(Math.round(q(0.1)))} و ${fa(Math.round(q(0.9)))} هرتز. `;
  out += `${fa(Math.round(100 * inGoal / v.length))}٪ از زمانِ حرف زدن، بلندی در اندازه‌ی هدف بود`;
  out += louder ? `، ${fa(Math.round(100 * louder / v.length))}٪ بلندتر و ${fa(Math.round(100 * (v.length - inGoal - louder) / v.length))}٪ آهسته‌تر.` : ` و ${fa(Math.round(100 * (v.length - inGoal) / v.length))}٪ آهسته‌تر.`;
  return out;
}
function vmStop(withSummary = true) {
  if (!vm.on) return;
  vm.on = false; clearInterval(vm.timer);
  try { vm.stream.getTracks().forEach(t => t.stop()); } catch (e) {}
  try { vm.ctx.close(); } catch (e) {}
  $("vmStart").textContent = "▶ شروع";
  $("vmLoudFill").style.width = "0"; $("vmLoudWord").textContent = "—"; $("vmPitch").textContent = "—"; $("vmTarget").disabled = true;
  if (withSummary) $("vmSummary").textContent = vmSummary();
}
async function vmStartMeter() {
  if (vm.on) return vmStop();
  stopReading();
  $("vmSummary").textContent = "";
  let mic;
  try { mic = await openMicrophone($("voiceMeterPanel"), { echoCancellation: false, noiseSuppression: false, autoGainControl: false }); }
  catch (e) { $("vmSummary").textContent = "به میکروفون دسترسی نیست. در تنظیمات دستگاه اجازه‌ی میکروفون را بدهید."; return; }
  if (!mic) return;
  const { stream, ctx } = mic, an = ctx.createAnalyser(); an.fftSize = 2048;
  ctx.createMediaStreamSource(stream).connect(an);
  Object.assign(vm, { on: true, ctx, stream, an, hist: [], voiced: [], floor: -60, last: 0 });
  vm.timer = setInterval(vmTick, VM_STEP);
  $("vmStart").textContent = "■ توقف";
  $("vmLoudGoal").style.insetInlineStart = vmPct(vmTargetDb()) + "%";
}
$("voiceMeterBtn").onclick = () => { $("moreTools").open = false; openPanel("voiceMeterPanel"); $("vmLoudGoal").style.insetInlineStart = vmPct(vmTargetDb()) + "%"; vmDraw(); };

/* ---------------- minimal pairs: two words that differ in one sound («سیر / شیر») ---------------- */
// «word=how it is said» where the reader's own guess is another word (سیر: seyr, «tour»)
const PAIR_SETS = [
  ["س / ش", "سیر=sir شیر|سال شال|سیب شیب|سور شور|سِن شِن"],
  ["ک / گ", "کُل گُل|کوش گوش|کَنج گَنج|کام گام|بانک بانگ"],
  ["ک / ت", "کار تار|کاج تاج|کُند تُند|کَرِه تَرِه|کور=kur تور"],
  ["گ / د", "گِل دِل|گوش دوش|گام دام|سَگ سَد|گور دور"],
  ["ر / ل", "بار بال|پُر پُل|رَنگ لَنگ|کار کال"],
  ["ب / پ", "بَر پَر|باک پاک|بَند پَند|بار پار"],
  ["ز / س", "زَر=zar سَر|زیر سیر=sir|زود سود|زال سال|زار سار|روز روس"],
  ["ج / چ", "جای چای|جاه چاه|جَنگ چَنگ|جیره چیره"],
  ["ت / د", "تار دار|تو دو|تیر دیر|تور دور|تَرد دَرد"],
  ["ق / گ", "غاز گاز|قَند گَند"],
].map(([name, list]) => ({ name, pairs: list.split("|").map(p => p.split(" ").map(w => { const [show, say] = w.split("="); return { show, say: say || "" }; })) }));
const pr = { set: 0, pair: null, last: null, mode: "hear", target: -1, pending: false, right: 0, total: 0, busy: false, can: false };
const pairBufs = new Map();
const pairBare = w => w.replace(/[ً-ْ]/g, "");
async function pairPlay(w) {
  if ($("pairsPanel").hidden) return;
  stopReading();
  const ctx = ensureAudio(), wanted = askedSound($("pairsPanel"));
  if (ctx.state === "suspended") await ctx.resume();
  const key = [S.settings.voice, S.settings.speed, w.show, w.say].join("|");
  let buf = pairBufs.get(key);
  if (!buf) {
    const payload = { text: w.show, voice: S.settings.voice, speed: S.settings.speed, quick: true };
    if (w.say) payload.spelling = w.say;
    const r = await api("/api/tts", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(payload) });
    const bytes = await r.arrayBuffer();
    if (bytes.byteLength <= 44) throw new Error("صدایی ساخته نشد.");
    buf = await ctx.decodeAudioData(bytes);
    if (pairBufs.size > 60) pairBufs.clear();
    pairBufs.set(key, buf);
  }
  if (!wanted()) return;
  await new Promise(done => {
    const src = ctx.createBufferSource();
    src.buffer = buf; src.connect(ctx.destination);
    let settled = false;
    const finish = () => { if (settled) return; settled = true; clearTimeout(tm); src.onended = null; done(); };
    const tm = setTimeout(finish, buf.duration * 1000 + 800);
    src.onended = finish;
    saying = { panel: $("pairsPanel"), stop: () => { try { src.stop(); } catch (_) {} finish(); } };
    src.start();
  });
}
function pairScore() {
  $("pairsScore").textContent = pr.total ? (pr.mode === "hear" ? "گوش کردن" : "گفتن") + ": " + fa(pr.right) + " از " + fa(pr.total) + " درست" : "";
}
function pairShow() {
  const [a, b] = pr.pair;
  $("pairsA").textContent = a.show; $("pairsB").textContent = b.show;
  [$("pairsA"), $("pairsB")].forEach((el, i) => {
    el.classList.remove("right", "wrong");
    el.classList.toggle("target", pr.mode === "say" && i === pr.target);
    el.setAttribute("aria-label", (pr.mode === "say" && i === pr.target ? "بگویید: " : "") + pr.pair[i].show + "، برای شنیدن بزنید");
  });
  if (pr.mode === "hear") {
    $("pairsAsk").textContent = pr.pending ? "کدام را شنیدید؟ روی آن بزنید." : "«پخش» را بزنید و گوش کنید.";
    $("pairsGo").textContent = pr.pending ? "▶ دوباره" : "▶ پخش";
  } else {
    $("pairsAsk").textContent = "بلند بگویید: «" + pr.pair[pr.target].show + "»";
    $("pairsGo").textContent = "🎤 بگویید";
  }
}
// a new pair from the chosen sounds, not the one just done
function pairNew() {
  const list = PAIR_SETS[pr.set].pairs;
  let p; do { p = list[Math.floor(Math.random() * list.length)]; } while (list.length > 1 && p === pr.last);
  pr.pair = pr.last = p;
  pr.pending = false;
  pr.target = Math.random() < 0.5 ? 0 : 1;
  pairShow();
}
function pairReset() { pr.right = pr.total = 0; pr.last = null; $("pairsResult").textContent = ""; pairScore(); pairNew(); }
function pairMode(m) {
  pr.mode = m;
  $("pairsModeHear").setAttribute("aria-pressed", m === "hear"); $("pairsModeSay").setAttribute("aria-pressed", m === "say");
  pairReset();
}
function pairSets() {
  $("pairsSounds").innerHTML = PAIR_SETS.map((s, i) => `<button type="button" role="radio" aria-checked="${i === pr.set}" aria-label="${esc(s.name.split(/\s*\/\s*/).map(x => `«${x}»`).join(" و "))}" data-set="${i}">${esc(s.name)}</button>`).join("");
}
$("pairsSounds").addEventListener("click", e => {
  const b = e.target.closest("[data-set]");
  if (!b) return;
  pr.set = +b.dataset.set;
  $("pairsSounds").querySelectorAll("[data-set]").forEach(x => x.setAttribute("aria-checked", x === b));
  pairReset();
});
$("pairsModeHear").onclick = () => pairMode("hear");
$("pairsModeSay").onclick = () => pairMode("say");
$("pairsNext").onclick = () => { $("pairsResult").textContent = ""; pairNew(); };
async function pairGuard(f) {
  if (pr.busy) return;
  pr.busy = true;
  try { await f(); } catch (e) {
    $("pairsResult").textContent = e && (e.name === "NotAllowedError" || e.name === "SecurityError") ? "اجازه‌ی میکروفون داده نشده است." : errorText(e, "انجام نشد.");
  } finally { pr.busy = false; }
}
$("pairsGo").onclick = () => pairGuard(async () => {
  if (pr.mode === "hear") {
    if (!pr.pending) { pr.target = Math.random() < 0.5 ? 0 : 1; pr.pending = true; $("pairsResult").textContent = ""; pairShow(); }
    await pairPlay(pr.pair[pr.target]);
    return;
  }
  const want = pr.pair[pr.target], other = pr.pair[1 - pr.target];
  $("pairsGo").disabled = true;
  $("pairsResult").textContent = "گوش می‌دهم…";
  try {
    const r = await listenOnce(6000, "pair", 0.9, {
      quiet: true, over: () => $("pairsPanel").hidden,
      query: "&words=" + encodeURIComponent(pairBare(want.show) + "|" + pairBare(other.show)),
      sending: () => { $("pairsResult").textContent = "می‌سنجم کدام را گفتید…"; },
    });
    const heard = clean(r.text);
    if (r.silent) { $("pairsResult").textContent = "صدایی از میکروفون نرسید. نزدیک‌تر و بلندتر بگویید."; return; }
    if (heard === pairBare(want.show)) {
      pr.right++; pr.total++;
      $("pairsResult").textContent = "آفرین! «" + want.show + "» شنیدم.";
      announce("آفرین");
      pairScore();
      await sleep(1300);
      pairNew();
    } else if (heard === pairBare(other.show)) {
      pr.total++;
      $("pairsResult").textContent = "«" + other.show + "» شنیدم. برای شنیدنِ «" + want.show + "» روی آن بزنید، بعد دوباره بگویید.";
      pairScore();
    } else {
      $("pairsResult").textContent = "واضح نشنیدم. فقط همین یک کلمه را آرام و شمرده بگویید.";
    }
  } finally { $("pairsGo").disabled = false; }
});
[$("pairsA"), $("pairsB")].forEach((el, i) => el.onclick = () => pairGuard(async () => {
  if (pr.mode === "hear" && pr.pending) {
    const ok = i === pr.target, want = pr.pair[pr.target];
    pr.pending = false; pr.total++; if (ok) pr.right++;
    el.classList.add(ok ? "right" : "wrong");
    if (!ok) $([ "pairsA", "pairsB" ][pr.target]).classList.add("right");
    $("pairsResult").textContent = ok ? "درست است: «" + want.show + "»." : "«" + want.show + "» بود. یک بار دیگر بشنوید.";
    pairScore();
    if (!ok) { await sleep(500); await pairPlay(want); }
    await sleep(ok ? 1000 : 700);
    pairNew();
    return;
  }
  await pairPlay(pr.pair[i]);
}));
$("pairsBtn").onclick = () => {
  $("moreTools").open = false;
  $("pairsModeSay").hidden = !pr.can;
  if (!$("pairsSounds").children.length) pairSets();
  if (!pr.can && pr.mode === "say") pr.mode = "hear";
  if (!pr.pair) pairMode(pr.mode); else pairShow();
  openPanel("pairsPanel");
};
$("vmStart").onclick = vmStartMeter;
$("vmTarget").onclick = () => {
  // the middle loudness of the last three seconds of voice becomes the goal
  const last = vm.voiced.slice(-Math.round(3000 / VM_STEP)).map(p => p.db).sort((a, b) => a - b);
  if (last.length < 10) return;
  const t = last[Math.floor(last.length / 2)];
  S.settings.voiceTarget = t; keepSettings();
  $("vmLoudGoal").style.insetInlineStart = vmPct(t) + "%";
  announce("بلندیِ هدف تنظیم شد.");
};
new MutationObserver(() => { if ($("voiceMeterPanel").hidden) vmStop(false); }).observe($("voiceMeterPanel"), { attributes: true, attributeFilter: ["hidden"] });
document.addEventListener("visibilitychange", () => { if (document.hidden) vmStop(); });

$("lowVisionPanelSwitch").onchange = e => { if (e.target.checked !== !!S.settings.lowVision) toggleLowVision(); };
// Khana's logo: on the start page it opens «درباره‌ی کتاب‌خوان»; with a text open it goes back to the start page
// (people expect the logo to lead home; a typed text stays in «نوشتن متن» to read again)
$("aboutBtn").onclick = () => S.doc ? closeCurrentDoc(false, "") : openPanel("aboutPanel");
// The app never goes online by itself: the update page's address is shown and can be copied, to open in a browser.
// The address to write to is copied in the same way: the app sends nothing.
async function copyLine(id, done) {
  const line = $(id).textContent;
  try { await api("/api/clip", { method: "POST", body: line }); toast(done); return; } catch (e) {
    if (isAndroidShell() || !e || e.locked || e.status !== 404) {
      return toast(errorText(e, "کپی انجام نشد."));
    }
  }
  try { await navigator.clipboard.writeText(line); toast(done); }
  catch (e) {
    const r = document.createRange(); r.selectNodeContents($(id));
    const sel = getSelection(); sel.removeAllRanges(); sel.addRange(r);
    toast("نشانی انتخاب شد؛ آن را کپی کنید.");
  }
}
$("updateCopy").onclick = () => copyLine("updateUrl", "نشانی کپی شد؛ آن را در مرورگر باز کنید.");
$("contactCopy").onclick = () => copyLine("contactMail", "نشانی ایمیل کپی شد؛ آن را در برنامه‌ی ایمیلتان بچسبانید.");
$("channelCopy").onclick = () => copyLine("contactChannel", "نشانی کانال کپی شد؛ آن را در تلگرام یا مرورگر باز کنید.");
$("lowVisionTop").onclick = () => toggleLowVision();
$("lowVisionSwitch").onchange = e => { if (e.target.checked !== !!S.settings.lowVision) toggleLowVision(); };
// (1.29) «نمایش درشت و پررنگ», the low-vision mode: one touch makes everything large and strong (yellow on black, large text and buttons, a large
// cursor, one sentence per line); a second touch brings back exactly what was set before
const LOW_VISION = { theme: "blackyellow", fontSize: 34, lineHeight: 2.6, uiScale: 1.3, cursor: "large", sentenceLines: true };
// (1.29: yellow on black, or white on black, as the reader chooses)
const lowVisionTheme = () => S.settings.lowVisionColor === "white" ? "black" : "blackyellow";
document.querySelectorAll("input[name=lvColor]").forEach(r => r.onchange = () => {
  S.settings.lowVisionColor = r.value;
  if (S.settings.lowVision) S.settings.theme = lowVisionTheme();
  setSetting("lowVisionColor", r.value);
});
function toggleLowVision() {
  const s = S.settings;
  if (!s.lowVision) {
    const prev = {};
    for (const k of Object.keys(LOW_VISION)) prev[k] = s[k];
    s.lowVisionPrev = prev;
    for (const [k, v] of Object.entries(LOW_VISION)) s[k] = k === "fontSize" ? Math.max(v, Number(s.fontSize) || 0) : v;
    s.theme = lowVisionTheme();
    s.lowVision = true;
    toast("حالت دید کم روشن شد. برای بازگشت به حالت عادی، روی همین پیام یا دکمه‌ی «Aa» در بالای صفحه بزنید.", () => {
      if (S.settings && S.settings.lowVision) toggleLowVision();
    });
  } else {
    const prev = s.lowVisionPrev && typeof s.lowVisionPrev === "object" ? s.lowVisionPrev : {};
    const normal = { theme: "modern", fontSize: 21, lineHeight: 2.2, uiScale: 1, cursor: "large", sentenceLines: true };
    for (const k of Object.keys(LOW_VISION)) s[k] = prev[k] !== undefined && prev[k] !== null ? prev[k] : normal[k];
    s.lowVision = false; s.lowVisionPrev = {};
    toast("نمایش معمولی برگشت.");
  }
  setSetting("lowVision", s.lowVision);
}
$("visionFontDown").onclick = () => setFontSize(Number(S.settings.fontSize) - 2);
$("visionFontUp").onclick = () => setFontSize(Number(S.settings.fontSize) + 2);
$("focusBtn").onclick = () => setSetting("focusMode", !S.settings.focusMode);
document.querySelectorAll('[data-ui-scale]').forEach(b => b.onclick = () => setSetting('uiScale', Number(b.dataset.uiScale)));
document.querySelectorAll('[data-vision-theme]').forEach(b => b.onclick = () => setSetting('theme', b.dataset.visionTheme));
$("moreTools").addEventListener('toggle', () => { if ($("moreTools").open) { if (window.syncBarHeight) window.syncBarHeight(); if ($("bookTools")) $("bookTools").open = false; } });
$("moreTools").addEventListener('click', e => { const btn = e.target.closest('button'); if (btn && !btn.closest('.text-size')) $("moreTools").open = false; });
if ($("bookTools")) {
  $("bookTools").addEventListener('toggle', () => { if ($("bookTools").open) { if (window.syncBarHeight) window.syncBarHeight(); if ($("moreTools")) $("moreTools").open = false; } });
  $("bookTools").addEventListener('click', e => { const btn = e.target.closest('button'); if (btn && !btn.closest('.text-size')) $("bookTools").open = false; });
  $("bookTools").addEventListener('keydown', e => {
    if (e.key === 'Escape' && $("bookTools").open) { e.preventDefault(); $("bookTools").open = false; $("bookTools").querySelector('summary').focus(); }
  });
}
document.addEventListener('pointerdown', e => {
  if (!$("moreTools").contains(e.target)) $("moreTools").open = false;
  if ($("bookTools") && !$("bookTools").contains(e.target)) $("bookTools").open = false;
});
$("moreTools").addEventListener('keydown', e => {
  if (e.key === 'Escape' && $("moreTools").open) { e.preventDefault(); $("moreTools").open = false; $("moreTools").querySelector('summary').focus(); }
});
$("helpBtn").onclick = $("welcomeHelp").onclick = () => openPanel("helpPanel");
// The guide, heard: for someone who cannot see it, or would rather listen. Its cards are opened as a text in the
// reader, so the usual buttons work on it (pause, back 15 seconds, next sentence). One card, or the whole guide.
// (the key said in hints: «کامند» on a Mac, «کنترل» on Windows and on a phone's keyboard)
const cmdWord = () => /Mac|iPhone|iPad/.test(navigator.platform || navigator.userAgent) && !isAndroidShell() ? "کامند" : "کنترل";
const keyNames = { "fn": "اِف اِن", "F2": "اِف دو", "⌘⇧V": "کامند و شیفت و V", "⌘⇧F": "کامند و شیفت و F", "⌘I": "کامند و I", "Option": "آپشن", "Space": "کلید فاصله", "Esc": "کلید اسکیپ", "Shift": "شیفت", "Ctrl": "کنترل", "⌘": "کامند", "←": "فلش چپ", "→": "فلش راست", "↑": "فلش بالا", "↓": "فلش پایین", "F1": "اِف یک" };
Object.assign(keyNames, { "⇧": "شیفت", "Enter": "اینتر", "Tab": "تب" });
const keySaid = k => keyNames[k.trim()] || k.replace(/[⌘⇧](?=\S)/g, "$&+").split("+").map(x => keyNames[x.trim()] || x.trim()).filter(Boolean).join(" و ");
function guideCardText(card) {
  const c = card.cloneNode(true);
  c.querySelectorAll(".guide-listen").forEach(b => b.remove());
  // (a part that is shut is not read: its name is said, so that it can be opened)
  const shut = [...c.querySelectorAll("details:not([open])")].map(d => { const s = d.querySelector("summary").textContent.trim(); d.remove(); return s; });
  c.querySelectorAll("summary").forEach(s => { const p = document.createElement("p"); p.textContent = s.textContent.replace(/[^.!?؟:]$/, "$&:"); s.replaceWith(p); });
  c.querySelectorAll("kbd").forEach(k => {
    k.textContent = keySaid(k.textContent);
    const n = k.nextSibling;  // two keys side by side: «… و …»
    if (n && n.nodeType === 3 && !n.textContent.trim() && n.nextSibling && n.nextSibling.nodeName === "KBD") n.textContent = " و ";
  });
  const said = s => s.replace(/\s+/g, " ").replace(/\s*\/\s*/g, " یا ").trim();
  const out = [];
  const h = c.querySelector("h3");
  if (h) out.push(said(h.textContent).replace(/[^.!?؟:]$/, "$&."));
  c.querySelectorAll("p, li, dl > div").forEach(n => {
    if (n.matches("dl > div")) { const t = said(n.querySelector("dt")?.textContent || ""), d = said(n.querySelector("dd")?.textContent || ""); if (t || d) out.push(`${t}: ${d}.`); }
    else if (!n.closest("li") || n.matches("li")) { const t = said(n.textContent); if (t) out.push(t); }
  });
  if (!h && !out.length && c.textContent.trim()) out.push(said(c.textContent).replace(/[^.!?؟:]$/, "$&."));
  if (shut.length) out.push(`برای بیشتر، در راهنما ${shut.map(s => `«${said(s)}»`).join(" و ")} را باز کنید.`);
  return out;
}
async function listenToGuide(cards) {
  const text = cards.flatMap(guideCardText).filter(Boolean).join("\n\n");
  if (!text) return;
  try {
    if (!await openingAlone(async () => {
      stopReading();
      await closing;
      const d = await (await api("/api/open?source=typed&finglish=0&name=" + encodeURIComponent("راهنمای کتاب‌خوان.txt"), { method: "POST", body: new TextEncoder().encode(text).buffer })).json();
      if (d.error) { toast(d.error); return false; }
      resetPdfFrame();
      lastTypedKey = "";
      S.doc = d; S.page = 1; S.view = "text"; S.letters = null;
      pageCache.clear();
      $("fileName").textContent = bookName(d.name);
      $("from").value = fa(1); $("to").value = fa(d.pages);
      $("welcome").hidden = true;
      $("helpPanel").hidden = true;
      loadLengths();
      await loadPage(1);
      return S.doc === d;
    })) return;
    // (readFrom settles only when the reading is over: the hint is given first)
    announce("راهنما خوانده می‌شود. با کلید فاصله مکث کنید؛ با شیفت و فلش بالا به عقب برگردید.");
    readFrom(0, 0, { reason: "در حال ساختن صدای راهنما…", readAhead: "now" });
  } catch (e) { toast(errorText(e, "خواندن راهنما شروع نشد.")); }
}
{
  const cards = () => [...document.querySelectorAll("#helpPanel .guide-card, #helpPanel > .panel-body > :is(p, .guide-part)")];
  $("guideListenAll").onclick = () => listenToGuide(cards());
  document.querySelectorAll("#helpPanel .guide-card").forEach(card => {
    const h = card.querySelector("h3");
    if (!h) return;
    const b = document.createElement("button");
    b.type = "button"; b.className = "guide-listen";
    b.setAttribute("aria-label", `گوش دادن به «${h.textContent.trim()}»`);
    b.innerHTML = '<svg class="gl-ic" viewBox="0 0 24 24" aria-hidden="true" focusable="false"><path d="M4 9.5h3.5L12 5.5v13l-4.5-4H4z" fill="currentColor"/><path d="M15.5 9a4 4 0 0 1 0 6" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/></svg>گوش دادن';
    b.onclick = () => listenToGuide([card]);
    h.after(b);
  });
}
$("openFileBtn").onclick = $("welcomeOpen").onclick = () => $("fileInput").click();
// a soft bell when the start page opens: three rising notes, made here (no sound file). Browsers may hold it back until the first tap.
function startChime() {
  try {
    const AC = window.AudioContext || window.webkitAudioContext;
    if (!AC) return;
    const ctx = new AC();
    [523.25, 659.25, 783.99].forEach((f, i) => {
      const t = ctx.currentTime + i * 0.22;
      const osc = ctx.createOscillator(), gain = ctx.createGain();
      osc.type = "sine";
      osc.frequency.value = f;
      gain.gain.setValueAtTime(0.0001, t);
      gain.gain.exponentialRampToValueAtTime(0.18, t + 0.02);
      gain.gain.exponentialRampToValueAtTime(0.0001, t + 1.1);
      osc.connect(gain).connect(ctx.destination);
      osc.start(t);
      osc.stop(t + 1.15);
    });
    setTimeout(() => ctx.close && ctx.close(), 2000);
  } catch (e) { /* no sound is fine */ }
}
// Reveal the Little Black Fish quotation by tapping the illustration or activating it from the keyboard.
{
  const art = $("jumpArt"), quote = $("waterQuote");
  if (art && quote) {
    const toggleQuote = () => {
      const open = art.classList.toggle("show-quote");
      art.setAttribute("aria-expanded", String(open));
      quote.hidden = !open;
      quote.setAttribute("aria-hidden", String(!open));
    };
    art.addEventListener("click", toggleQuote);
    art.addEventListener("keydown", e => {
      if (e.key === "Enter" || e.key === " ") { e.preventDefault(); toggleQuote(); }
    });
  }
}

// Samad Behrangi's books, which come with the app (web/books; sources in THIRD_PARTY_NOTICES.md), in the order he wrote
// them: year, then title, file, pages and date (from the books' own end notes and the list of his works in samad-34; a tale
// out of «افسانه‌های آذربایجان» has that volume's year; a collection stands at its last piece)
const SHELF = [
  ["۱۳۳۸", [["عادت", "samad-14.pdf", 7, "زمستان ۱۳۳۸"]]],
  ["۱۳۴۰", [["تلخون", "samad-12.pdf", 25, "اردیبهشت ۱۳۴۰"], ["نامه به اداره‌ی فرهنگ آذرشهر", "samad-39.pdf", 5, "اسفند ۱۳۴۰"]]],
  ["۱۳۴۱", [["کلاغ سیاهه", "samad-41.pdf", 43, "ترجمه با بهروز دهقانی، ۱۳۴۱"]]],
  ["۱۳۴۲", [["بی‌نام", "samad-13.pdf", 12, "اردیبهشت ۱۳۴۲"], ["پاره‌پاره", "samad-44.pdf", 107, "گردآوری، ترجمه از ترکی، ۱۳۴۲"]]],
  ["۱۳۴۴", [["افسانه‌های آذربایجان، جلد اول", "samad-35.pdf", 201, "اردیبهشت ۱۳۴۴"], ["قصه‌ی آه", "samad-16.pdf", 10, "۱۳۴۴"], ["آدی و بودی", "samad-17.pdf", 9, "۱۳۴۴"], ["گرگ و گوسفند", "samad-20.pdf", 2, "۱۳۴۴"], ["موش گرسنه", "samad-21.pdf", 4, "۱۳۴۴"], ["دیداری از روستاها", "samad-31.pdf", 32, "خرداد و تیر ۱۳۴۴"], ["کندوکاو در مسائل تربیتی ایران", "samad-33.pdf", 116, "تابستان ۱۳۴۴"], ["اولدوز و کلاغ‌ها", "samad-02.pdf", 64, "پاییز ۱۳۴۴"], ["سه مقاله درباره‌ی دستور زبان", "samad-28.pdf", 20, "۱۳۴۱ تا ۱۳۴۴"], ["رنگین‌کمان", "samad-42.pdf", 14, "۱۳۴۳ تا ۱۳۴۴"]]],
  ["۱۳۴۵", [["سخنی درباره‌ی درس تاریخ", "samad-29.pdf", 17, "اردیبهشت ۱۳۴۵"], ["کچل کفترباز", "samad-04.pdf", 22, "۱۳۴۵"], ["متل‌ها و چیستان‌ها", "samad-43.pdf", 57, "با بهروز دهقانی، ترجمه از ترکی، ۱۳۴۵"]]],
  ["۱۳۴۶", [["اولدوز و عروسک سخنگو", "samad-03.pdf", 53, "پاییز ۱۳۴۶"], ["پسرک لبوفروش", "samad-05.pdf", 9, "آذر ۱۳۴۶"], ["افسانه‌ی محبت", "samad-24.pdf", 16, "زمستان ۱۳۴۶"], ["ماهی سیاه کوچولو", "samad-01.pdf", 24, "زمستان ۱۳۴۶"]]],
  ["۱۳۴۷", [["نامه به ایرج افشار", "samad-40.pdf", 2, "احتمالاً فروردین ۱۳۴۷"], ["افسانه‌های آذربایجان، جلد دوم", "samad-36.pdf", 217, "اردیبهشت ۱۳۴۷"], ["به‌دنبال فلک", "samad-18.pdf", 5, "۱۳۴۷"], ["بز ریش‌سفید", "samad-19.pdf", 6, "۱۳۴۷"], ["ادبیات کودکان", "samad-11.pdf", 5, "اردیبهشت ۱۳۴۷"], ["پوست نارنج", "samad-15.pdf", 10, "مرداد ۱۳۴۷"], ["یک هلو و هزار هلو", "samad-22.pdf", 25, "تابستان ۱۳۴۷"], ["۲۴ ساعت در خواب و بیداری", "samad-23.pdf", 48, "تابستان ۱۳۴۷"], ["کوراوغلو و کچل‌حمزه", "samad-06.pdf", 57, "تابستان ۱۳۴۷"], ["نیشخندها و ریشخندها", "samad-27.pdf", 35, "۱۳۴۳ تا ۱۳۴۷"], ["چند حرف درباره‌ی شناخت", "samad-25.pdf", 39, "۱۳۴۴ تا ۱۳۴۷"], ["هنر و ادبیات", "samad-26.pdf", 85, "۱۳۴۴ تا ۱۳۴۷"], ["نامه‌های صمد بهرنگی", "samad-37.pdf", 144, "نامه‌ها تا ۱۳۴۷"], ["آذربایجان در جنبش مشروطه", "samad-32.pdf", 28, "چاپ آذر ۱۳۴۷"]]],
  ["تاریخ نوشتن معلوم نیست", [["سرگذشت دومرول دیوانه‌سر", "samad-07.pdf", 18, "چاپ ۱۳۴۸"], ["پیرزن و جوجه طلایی‌اش", "samad-08.pdf", 6, "چاپ ۱۳۴۸"], ["دو گربه روی دیوار", "samad-09.pdf", 5, "چاپ ۱۳۴۸"], ["سرگذشت دانه‌ی برف", "samad-10.pdf", 4, "چاپ ۱۳۴۸"], ["مجموعه مقاله‌ها (اسکن)", "samad-34.pdf", 306, "چاپ تیر ۱۳۴۸"], ["شش مقاله درباره‌ی شناخت و تاریخ", "samad-30.pdf", 110, "گزیده، بی‌تاریخ"], ["مزارات متبرکه‌ی تبریز", "samad-38.pdf", 12, "با بهروز دهقانی"]]],
];
// His friends' books, on a row of their own, grouped by writer (their dates of writing are not known), and the years of his life
const FRIENDS = [
  ["بهروز دهقانی", [["ملخ‌ها", "friend-01.pdf", 39, "بهروز دهقانی"], ["مقاله‌ها و نقدها", "friend-02.pdf", 24, "بهروز دهقانی"]]],
  ["درباره‌ی صمد", [["سالشمار صمد بهرنگی", "friend-03.pdf", 8, "گردآورنده: داریوش آزادی"]]],
];
// Where each book's text comes from: under it in the list, at the foot of the shelf, and in the line shown when it
// is opened (the full record is THIRD_PARTY_NOTICES.md)
const SOURCES = {};
{
  const from = (text, ...files) => { for (const f of files) SOURCES[typeof f === "number" ? `samad-${String(f).padStart(2, "0")}.pdf` : f] = text; };
  const wiki = "متن از ویکی‌نبشته (fa.wikisource.org)", site = "PDF از سایت پیشین samadbehrangi.com";
  from(wiki, 1);
  from(`از کتاب «قصه‌های بهرنگ»؛ ${wiki}`, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 23);
  from(`از کتاب «تلخون»؛ ${wiki}`, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21);
  from(site, 22, 33);
  from(`برگرفته از samad-behrangi.blogspot.com؛ ${site}`, 24);
  from(`${site} (نسخه‌ی بایگانی اینترنت)`, 25, 26, 27, 28, 29);
  from("اسکن کتاب چاپی، از ویکی‌انبار (commons.wikimedia.org)؛ متن از روی تصویر صفحه‌ها بازبینی شده", 30);
  from("نسخه‌ی رایگان PDF", 31, 32);
  from("اسکن چاپ اول، انتشارات شمس، تبریز، ۱۳۴۸؛ متن از روی تصویر صفحه‌ها بازبینی شده", 34);
  from("چاپ دوم، انتشارات نیل، ۱۳۴۸؛ متن از روی تصویر صفحه‌ها", 35);
  from("چاپ انتشارات نیل، ۱۳۴۸؛ متن از روی تصویر صفحه‌ها", 36);
  from("چاپ انتشارات امیرکبیر، ۱۳۵۷؛ متن از روی تصویر صفحه‌ها", 37);
  from("مجلد تایپی آثار بهروز دهقانی", 38, "friend-01.pdf", "friend-02.pdf");
  from("کتابخانه‌ی نشر کارگری سوسیالیستی (nashr.de)، بازنویس: یاشار آذری، ۱۳۸۵", "friend-03.pdf");
  from("siahkal.com، به نقل از «مجموعه‌ی کامل آثار صمد بهرنگی» گردآوری اسد بهرنگی، جلد ۱، ص ۳۵۴", 39);
  from("مقاله‌ی یونس لیثی دریلو، «نامه‌ای فراموش‌شده از صمد بهرنگی به ایرج افشار»، فصلنامه‌ی «مطالعات تاریخ آذربایجان و ترک»، شماره‌ی ۷، بهار ۱۴۰۴", 40);
  from("ترجمه‌ی چهار قصه از مامین سیبیریاک (با بهروز دهقانی)؛ متن از روی تصویر صفحه‌های چاپی", 41);
  from("شش قصه از کتاب‌های ترکی؛ متن از روی تصویر صفحه‌های چاپی", 42);
  from("ترجمه‌ی فارسی تازه (به کمک هوش مصنوعی) از بخشی از «قوشماجالار، تاپماجالار»؛ اصل ترکی از turuz.com", 43);
  from("ترجمه‌ی فارسی تازه (به کمک هوش مصنوعی) از بخشی از «پاره‌پاره»؛ اصل ترکی از turuz.com", 44);
}
// The photos beside Samad's portrait: file, width, height, what is seen in it, and under it what is known of it (the
// third: from the handwriting on the photo itself; the sixth: from the line printed under it)
const PHOTOS = [
  ["photo-1.jpg", 774, 496, "مردی با عینک، کلاه بافتنی و شال‌گردن بلند که می‌خندد، کنار پسربچه‌ای با موی فرفری"],
  ["photo-2.jpg", 184, 288, "مردی با عینک، کلاه زمستانی و شال‌گردن"],
  ["photo-3.jpg", 1200, 782, "معلمی کنار شاگردانش که پای دیوار نشسته‌اند و کتاب می‌خوانند", "آخیرجان، ۱۳۴۴", "روی عکس نوشته شده که هدیه‌ی دانش‌آموزان آخیرجان به گوهرمراد است؛ امضا: «معلم مربوطه، صمد»."],
  ["photo-4.jpg", 660, 371, "سه مرد و گروهی پسربچه جلو پنجره‌ی یک ساختمان"],
  ["photo-5.jpg", 447, 447, "کلاس درس: دو پسربچه پشت میز، جلو تخته‌سیاه، و دو مرد پشت میز کنارشان"],
  ["photo-6.jpg", 1199, 988, "مردی با عینک و سبیل کنار گروهی پسر، روی صندلی‌های چوبی در آفتاب", "آخیرجان، آذر ۱۳۴۴", "زیر عکس چاپ شده: «صمد با بچه‌های آخیرجان، آذر ۴۴»."],
  ["photo-7.jpg", 219, 320, "مردی جوان با عینک و سبیل"],
  ["photo-8.jpg", 476, 600, "مردی جوان با سبیل، کت پشمی و پیراهن سفید"],
];
// The niche in the picture: the books themselves standing on its shelves, beside Samad's photo; each opens with one
// click (the photo is loaded only when opened, and let go again when closed)
{
  const spot = $("shelfSpot"), view = $("shelfView"), img = $("shelfImg");
  let opener = null;
  if (spot && view && img) {
    document.body.appendChild(view);   // over the whole window, not inside the start page's card
    const close = () => {
      if (view.hidden) return false;
      view.hidden = true; for (const i of view.querySelectorAll("img")) i.removeAttribute("src");
      syncModalState();
      (opener && opener.offsetParent ? opener : spot).focus({ preventScroll: true });
      return true;
    };
    // the photos stand framed on the first board; one touched is shown large
    for (const [file, width, height, seen, name, words] of PHOTOS) {
      const b = document.createElement("button"), pic = document.createElement("img");
      b.type = "button"; b.className = "shelf-photo"; b.classList.toggle("tall", height > width);
      b.setAttribute("aria-label", `بزرگ دیدن عکس: ${name ? name + "؛ " : ""}${seen}`);
      pic.alt = ""; pic.width = width; pic.height = height; pic.dataset.src = "./" + file;
      b.append(pic);
      if (name) { const under = document.createElement("span"); under.textContent = name; b.append(under); }
      b.onclick = () => {
        const large = $("photoLarge");
        $("photoTitle").textContent = name || "عکس طاقچه";
        large.src = "./" + file; large.alt = seen; large.width = width; large.height = height;
        large.style.width = Math.max(width, 320) + "px";
        $("photoWords").textContent = words || "";
        openPanel("photoPanel");
      };
      $("shelfPhotos").append(b);
    }
    const openBook = async (title, file) => {
      if (S.opening) return toast(WAIT_FOR_FILE);
      close();
      let pdf;
      try { pdf = new File([await (await api("/books/" + file)).blob()], title + ".pdf"); }
      catch (_) { return toast("این کتاب باز نشد."); }
      ensureAudio();
      await openFile(pdf);
      // (where it comes from, after the line on how many pages it has)
      if (SOURCES[file] && S.doc && S.doc.name === pdf.name) { $("note").append(` منبع: ${SOURCES[file]}.`); $("note").hidden = false; }
    };
    // one spine for each book, standing in the order of writing: the more pages, the thicker (square root, so that a
    // tale of two pages still has a spine to touch and a book of 306 does not fill the shelf); a tag under the first
    // book of each year
    const shelf = $("shelfBooks"), friends = $("friendBooks"), about = $("shelfAbout"), idle = about.textContent;
    let n = 0;
    for (const [row, group, books] of [...SHELF.map(g => [shelf, ...g]), ...FRIENDS.map(g => [friends, ...g])]) {
      books.forEach(([title, file, pages, date], i) => {
        const slot = document.createElement("div"), b = document.createElement("button");
        const name = document.createElement("span"), more = document.createElement("span");
        slot.className = "shelf-slot";
        b.type = "button"; b.className = "shelf-book";
        name.className = "shelf-name"; name.textContent = title;
        more.className = "shelf-pages"; more.textContent = `${date} · ${fa(pages)} صفحه`;
        b.append(name, more);
        const source = SOURCES[file] ? `منبع: ${SOURCES[file]}` : "";
        if (source) {
          const from = document.createElement("span");
          from.className = "shelf-source"; from.id = "source-" + file.replace(".pdf", ""); from.textContent = source;
          b.append(from);
        }
        // (each book keeps its own cloth and height; thick ones are bound, the thinnest are stapled booklets)
        const thick = Math.round(22 + Math.sqrt(pages) * 3.1);
        b.style.setProperty("--w", thick + "px");
        b.style.setProperty("--h", (pages >= 100 ? 244 : 212) + (n * 37) % 23 - (pages < 12 ? 14 : 0) + "px");
        b.dataset.cloth = String((n * 5 + (n >> 3)) % 8);
        b.dataset.bind = pages >= 100 ? "hard" : pages < 12 ? "stapled" : "paper";
        b.setAttribute("aria-label", `باز کردن «${title}»، ${date}، ${fa(pages)} صفحه${source && "، " + source}`);   // (a description would be said before the name)
        const show = () => { about.textContent = `«${title}» — ${date} · ${fa(pages)} صفحه${source && " — " + source}`; };
        b.addEventListener("pointerenter", show);
        b.addEventListener("focus", show);
        b.addEventListener("pointerleave", () => { about.textContent = idle; });
        b.onclick = () => { ensureAudio(); openBook(title, file); };
        slot.append(b);
        if (!i) {
          const tag = document.createElement("h3");
          tag.textContent = row === friends || /[۰-۹]/.test(group) ? group : "بی‌تاریخ";
          slot.append(tag);
        }
        row.append(slot);
        n++;
      });
    }
    // the same books as a plain list, for large letters; chosen already in the easy-reading and black-and-contrast looks
    const asList = $("shelfAsList");
    let chosen = null;
    const setList = on => {
      view.classList.toggle("as-list", on);
      asList.setAttribute("aria-pressed", on ? "true" : "false");
      asList.textContent = on ? "نمایش به صورت طاقچه" : "نمایش به صورت فهرست";
    };
    asList.addEventListener("click", () => { chosen = !view.classList.contains("as-list"); setList(chosen); });
    // (a long name on a thin spine gets smaller letters until it fits)
    const fit = () => {
      for (const s of view.querySelectorAll(".shelf-name")) {
        s.style.fontSize = "";
        if (view.classList.contains("as-list")) continue;
        for (let px = 14; px > 9 && (s.scrollHeight > s.clientHeight + 1 || s.scrollWidth > s.clientWidth + 1); px -= .5) s.style.fontSize = (px - .5) + "px";
      }
    };
    asList.addEventListener("click", fit);
    const open = e => {
      e.stopPropagation(); opener = e.currentTarget;
      img.src = "./samad-photo.jpg";
      for (const p of view.querySelectorAll("img[data-src]")) p.src = p.dataset.src;
      const d = document.documentElement.dataset;
      setList(chosen !== null ? chosen : d.lowvision === "1" || d.theme === "black" || d.theme === "blackyellow");
      view.hidden = false; syncModalState(); view.querySelector(".shelf-book").focus({ preventScroll: true });
      view.querySelector(".shelf-card").scrollTop = 0;
      fit();
      if (document.fonts) document.fonts.ready.then(fit);
    };
    spot.addEventListener("click", open);
    $("shelfOpen2").addEventListener("click", open);
    spot.addEventListener("keydown", e => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); open(e); } });
    $("shelfClose").addEventListener("click", close);
    view.addEventListener("click", e => { if (e.target === view) close(); });
    view.addEventListener("keydown", e => { if (e.key === "Escape") { e.stopPropagation(); close(); } else if (e.key === "Tab") {
      // (the focus stays in the shelf: from the last button to the first, and back)
      const all = [...view.querySelectorAll("button")], last = all[all.length - 1];
      if (e.shiftKey && document.activeElement === all[0]) { e.preventDefault(); last.focus(); }
      else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); all[0].focus(); }
    } });
    window.khanaCloseShelf = close;
  }
}
// The words of «اولدوز» on the blackboard: a tap opens it in larger letters, with «گوش دادن» (the tap stays on the
// board: it does not also show the picture's sentence)
{
  const board = $("boardBio");
  $("bioOpen2").onclick = () => openPanel("bioPanel");
  if (board) {
    board.addEventListener("click", e => { e.stopPropagation(); openPanel("bioPanel"); });
    board.addEventListener("keydown", e => { if (e.key === "Enter" || e.key === " ") e.stopPropagation(); });
    // the writing keeps to the board at every width of the picture (a font size would not do: Android has a smallest one,
    // and the phone's own text size is laid over it)
    const writing = board.querySelector(".bio-in");
    const fit = () => {
      const k = Math.min(board.clientWidth * .97 / writing.offsetWidth, board.clientHeight * .95 / writing.offsetHeight);
      if (Number.isFinite(k) && k > 0) writing.style.transform = `translate(-50%, -50%) scale(${k})`;
    };
    if (typeof ResizeObserver !== "undefined") { const o = new ResizeObserver(fit); o.observe(board); o.observe(writing); }
    fit();
  }
  // the large board: its writing grows with two fingers, the buttons, + and -, or Ctrl and the wheel, and the lines break anew
  const panel = $("bioPanel"), card = panel.querySelector(".bio-card");
  let zoom = 1, apart = 0;
  const setZoom = z => {
    zoom = Math.min(3, Math.max(1, z));
    card.style.setProperty("--bio-zoom", zoom);
    $("bioPct").textContent = pct(Math.round(zoom * 20) / 20);
    $("bioOut").disabled = zoom <= 1; $("bioIn").disabled = zoom >= 3;
  };
  $("bioIn").onclick = () => setZoom(zoom + .25);
  $("bioOut").onclick = () => setZoom(zoom - .25);
  const spread = e => Math.hypot(e.touches[0].clientX - e.touches[1].clientX, e.touches[0].clientY - e.touches[1].clientY);
  panel.addEventListener("touchstart", e => { apart = e.touches.length === 2 ? spread(e) : 0; }, { passive: true });
  panel.addEventListener("touchmove", e => {
    if (e.touches.length !== 2 || !apart) return;
    e.preventDefault();
    const now = spread(e);
    setZoom(zoom * now / apart);
    apart = now;
  }, { passive: false });
  panel.addEventListener("touchend", () => { apart = 0; }, { passive: true });
  panel.addEventListener("wheel", e => { if (e.ctrlKey) { e.preventDefault(); setZoom(zoom * Math.exp(-e.deltaY / 200)); } }, { passive: false });
  // (two fingers on a Mac's trackpad)
  let atStart = 1;
  panel.addEventListener("gesturestart", e => { e.preventDefault(); atStart = zoom; });
  panel.addEventListener("gesturechange", e => { e.preventDefault(); setZoom(atStart * e.scale); });
  panel.addEventListener("keydown", e => {
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    if (e.key === "+" || e.key === "=") { e.preventDefault(); setZoom(zoom + .25); }
    else if (e.key === "-") { e.preventDefault(); setZoom(zoom - .25); }
  });
  setZoom(1);
}

/* ---------------- opening ---------------- */
// pictures (a photo of a page, a screenshot): read with the app's text recognition, one page per picture
const isImage = f => /\.(png|jpe?g|webp|gif|bmp|heic|tiff?)$/i.test(f.name) || /^image\//.test(f.type || "");
const MAX_IMAGE_PIXELS = 40_000_000;
const MAX_UPLOAD_BYTES = 300 * 1024 * 1024;
// Inspect PNG/GIF/JPEG/WebP header dimensions BEFORE decoding so a tiny decompression bomb cannot OOM the renderer.
async function checkImageHeaderPixels(file) {
  try {
    const head = new Uint8Array(await file.slice(0, 65536).arrayBuffer());
    const dv = new DataView(head.buffer);
    let w = 0, h = 0;
    if (head.length >= 24 && head[0] === 0x89 && head[1] === 0x50 && head[2] === 0x4E && head[3] === 0x47) {
      w = dv.getUint32(16, false); h = dv.getUint32(20, false); // PNG IHDR
    } else if (head.length >= 10 && head[0] === 0x47 && head[1] === 0x49 && head[2] === 0x46) {
      w = dv.getUint16(6, true); h = dv.getUint16(8, true); // GIF
    } else if (head.length >= 30 && head[0] === 0x52 && head[1] === 0x49 && head[2] === 0x46 && head[3] === 0x46 && head[8] === 0x57 && head[9] === 0x45 && head[10] === 0x42 && head[11] === 0x50) {
      const chunk = String.fromCharCode(head[12], head[13], head[14], head[15]);
      if (chunk === "VP8 " && head.length >= 30) { w = dv.getUint16(26, true) & 0x3FFF; h = dv.getUint16(28, true) & 0x3FFF; }
      else if (chunk === "VP8L" && head.length >= 25) { const b = dv.getUint32(21, true); w = (b & 0x3FFF) + 1; h = ((b >> 14) & 0x3FFF) + 1; }
      else if (chunk === "VP8X" && head.length >= 30) { w = 1 + (head[24] | (head[25] << 8) | (head[26] << 16)); h = 1 + (head[27] | (head[28] << 8) | (head[29] << 16)); }
    } else if (head.length >= 4 && head[0] === 0xFF && head[1] === 0xD8) {
      let off = 2;
      while (off + 8 < head.length) {
        if (head[off] !== 0xFF) break;
        const m = head[off + 1];
        if (m === 0xD8 || m === 0xD9 || m === 0x01 || (m >= 0xD0 && m <= 0xD7)) { off += 2; continue; }
        const segLen = dv.getUint16(off + 2, false);
        if (segLen < 2) break;
        if ((m >= 0xC0 && m <= 0xC3) || (m >= 0xC5 && m <= 0xC7) || (m >= 0xC9 && m <= 0xCB) || (m >= 0xCD && m <= 0xCF)) {
          h = dv.getUint16(off + 5, false); w = dv.getUint16(off + 7, false); break;
        }
        off += 2 + segLen;
      }
    }
    if (w > 0 && h > 0 && w * h > MAX_IMAGE_PIXELS) {
      throw new Error("ابعاد این تصویر بیش از حد بزرگ و ناامن است: " + file.name);
    }
  } catch (e) {
    if (e && /ناامن/.test(e.message)) throw e;
  }
}
async function openImages(files, going) {
  // (limits: the pictures are decoded in the page; a huge one is refused before anything is drawn)
  if (files.length > 50) throw new Error("حداکثر ۵۰ تصویر را می‌توان با هم باز کرد.");
  if (files.some(f => f.size > 80 * 1024 * 1024)) throw new Error("یکی از تصویرها خیلی بزرگ است (بیشتر از ۸۰ مگابایت).");
  const pages = [];
  for (let i = 0; i < files.length; i++) {
    if (!going()) throw new Error(GIVEN_UP);
    note(`در حال خواندن تصویر ${fa(i + 1)} از ${fa(files.length)}…`);
    await checkImageHeaderPixels(files[i]);
    let bmp;
    try { bmp = await createImageBitmap(files[i]); } catch (e) { throw new Error("این تصویر باز نشد: " + files[i].name); }
    try {
      if (bmp.width * bmp.height > MAX_IMAGE_PIXELS) throw new Error("تصویر خیلی بزرگ است: " + files[i].name);
      // (about the size of a page scanned at 250 dpi: large pictures are made smaller, small ones larger)
      // (a wide picture may be an open book, two pages: it keeps more of its detail)
      const long = Math.max(bmp.width, bmp.height), most = bmp.width > bmp.height * 1.2 ? 4400 : 3200, k = long > most ? most / long : long < 1600 ? Math.min(2, 2200 / long) : 1;
      const w = Math.max(1, Math.round(bmp.width * k)), h = Math.max(1, Math.round(bmp.height * k));
      const cv = document.createElement("canvas"); cv.width = w; cv.height = h;
      const cx = cv.getContext("2d", { willReadFrequently: true });
      cx.fillStyle = "#fff"; cx.fillRect(0, 0, w, h); cx.drawImage(bmp, 0, 0, w, h);
      const px = cx.getImageData(0, 0, w, h).data, body = new Uint8Array(8 + w * h), dv = new DataView(body.buffer);
      dv.setUint32(0, w, true); dv.setUint32(4, h, true);
      for (let j = 0, o = 8; j < px.length; j += 4, o++) body[o] = (px[j] * 77 + px[j + 1] * 150 + px[j + 2] * 29) >> 8;
      cv.width = 0; cv.height = 0;
      const r = await (await api("/api/ocr_image", { method: "POST", body: body.buffer })).json();
      if (r.error) throw new Error(r.error);
      pages.push(r.paragraphs || []);
    } finally {
      try { bmp.close(); } catch (_) {}
    }
  }
  if (!pages.some(p => p.length)) throw new Error("در این تصویر متنی پیدا نشد.");
  const name = files.length === 1 ? files[0].name : files[0].name.replace(/\.[^.]+$/, "") + " (+" + (files.length - 1) + ").png";
  return await (await api("/api/open_pages?name=" + encodeURIComponent(name), { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ pages }) })).json();
}
function setOpening(busy) {
  S.opening = busy;
  $("mainContent").setAttribute("aria-busy", String(busy));
  for (const id of ["openFileBtn", "welcomeOpen", "fileInput", "typeBtn", "typeBtn2"]) $(id).disabled = busy;
  $("openFileLabel").textContent = busy ? "در حال باز کردن…" : "باز کردن فایل دیگر";
  $("welcomeOpen").textContent = busy ? "در حال آماده کردن متن…" : "انتخاب متن برای خواندن";
  if (!busy) {
    const cancel = $("openCancel"), here = document.activeElement === cancel;
    cancel.hidden = true; cancel.onclick = null;
    if (here && !S.doc) $("welcomeOpen").focus();
  }
  syncWelcomeMedia();
}
// One file or text is opened at a time. Two at once took each other's pages away: a help card listened to while a book was still
// being opened left the book without its PDF reader, and its scanned pages could not be read any more.
const WAIT_FOR_FILE = "لطفاً صبر کنید تا فایل باز شود.";
async function openingAlone(work) {
  if (S.opening) { toast(WAIT_FOR_FILE); return false; }
  setOpening(true);
  try { return await work(); } finally { setOpening(false); }
}
// A file that takes long to open from the start page can be given up (with a book open, «بستن» ends it). The core holds one book: one
// it still makes then is shut as soon as it is there, and the next file waits for that.
const GIVEN_UP = "باز کردن فایل لغو شد.";
function openingOrGivenUp(work, stop) {
  if (S.doc) return work;
  let timer;
  return Promise.race([work, new Promise((_, no) => {
    timer = setTimeout(() => {
      const cancel = $("openCancel");
      cancel.onclick = () => {
        stop();
        closing = closing.then(() => work).then(d => jpost("/api/close?doc=" + d.id, {})).catch(() => {});
        no(new Error(GIVEN_UP));
      };
      cancel.hidden = false;
    }, 1000);
  })]).finally(() => clearTimeout(timer));
}
async function verifyFileMagic(file) {
  if (file.size > MAX_UPLOAD_BYTES) throw new Error("فایل خیلی بزرگ است (بیشتر از ۳۰۰ مگابایت).");
  const head = new Uint8Array(await file.slice(0, 1024).arrayBuffer());
  if (/\.pdf$/i.test(file.name)) {
    const sig = String.fromCharCode(...head);
    if (!sig.includes("%PDF-")) throw new Error("این فایل ساختار معتبر PDF ندارد و به دلایل امنیتی باز نشد.");
  } else if (/\.(docx|epub|odt|pptx)$/i.test(file.name)) {
    if (head.length < 4 || head[0] !== 0x50 || head[1] !== 0x4B) {
      throw new Error("این فایل ساختار معتبر فشرده‌سازی ندارد و باز نشد.");
    }
  }
}
/* ---------------- where each book was left ----------------
   Opening the same file again goes on from the page and paragraph where reading stopped. Kept in the settings (so App
   Lock encrypts it and «پاک کردن همه» removes it) under a number made from the file, not under its name; the last 40 books. */
const PLACES_KEPT = 40;
function placeKey(file, d) {
  const s = `${file.name}|${file.size}|${d.pages}`;
  let h = 0x811c9dc5;
  for (let i = 0; i < s.length; i++) { h ^= s.charCodeAt(i); h = Math.imul(h, 0x01000193) >>> 0; }
  return "b" + h.toString(36);
}
function savedPlace(d) {
  const all = S.settings.positions;
  const at = d.placeKey && all && typeof all === "object" ? all[d.placeKey] : null;
  if (!at || !Number.isInteger(at.page) || at.page < 1 || at.page > d.pages) return null;
  const p = Number.isInteger(at.p) && at.p > 0 ? at.p : 0;
  return at.page > 1 || p > 0 ? { page: at.page, p } : null;
}
function rememberPlace() {
  const key = S.doc && S.doc.placeKey;
  if (!key) return;
  const at = reader.active ? currentPiece() : null;
  const page = at && at.page ? at.page : S.page, p = at && at.page === page && at.p > 0 ? at.p | 0 : 0;
  if (!(S.settings.positions && typeof S.settings.positions === "object")) S.settings.positions = {};
  const all = S.settings.positions, old = all[key];
  if (old && old.page === page && old.p === p) return;
  all[key] = { page, p, t: Math.floor(Date.now() / 60000) };
  const keys = Object.keys(all);
  if (keys.length > PLACES_KEPT) keys.sort((a, b) => (all[a].t || 0) - (all[b].t || 0)).slice(0, keys.length - PLACES_KEPT).forEach(k => delete all[k]);
  keepSettings();
}
document.addEventListener("visibilitychange", () => { if (document.hidden) rememberPlace(); });
// the first page with text (covers are often pictures), read from its start
// (a first page may take long, translated or read from a picture: another book is not read into, nor a page turned to meanwhile left again)
const stillOpen = d => S.doc === d && !S.opening;
async function readFromTheStart(d, { play, handover } = {}) {
  let n = 1;
  // (handover: the phone's reading service waits for this book; turning to a page must not stop it)
  await loadPage(n, handover);
  if (!d.hasText || !(play || S.settings.autoPlay)) return;
  while (stillOpen(d) && !S.paras.length && (n = S.page === n ? n + 1 : S.page) <= d.pages) await loadPage(n, handover);
  if (stillOpen(d) && S.paras.length) readFrom(0, 0, { handover });
}
/* ---------------- recent books on the start screen ----------------
   The last 5 books opened (not pictures or typed text) keep a copy inside the app, so one tap opens them again where reading
   stopped. The list is in the settings; the copies in the app's own folder, encrypted with App Lock (/api/recent_book).
   «پاک کردن همه», turning the setting off and changing the app lock remove them. */
const RECENT_KEPT = 5, RECENT_MAX_BYTES = 100 * 1024 * 1024;
let recentHave = null, recentWork = Promise.resolve();   // (the copies are kept one after another)
function recentList() {
  const all = S.settings && S.settings.recent && typeof S.settings.recent === "object" ? S.settings.recent : {};
  return Object.entries(all).filter(([, v]) => v && typeof v.n === "string")
    .map(([key, v]) => ({ key, name: v.n, pages: v.p | 0, t: Number(v.t) || 0 })).sort((a, b) => b.t - a.t);
}
async function keepRecent(file, d) {
  if (S.settings.recentCopies !== true || !d.placeKey || isImage(file) || !file.size || file.size > RECENT_MAX_BYTES) return;
  const key = d.placeKey;
  if (!(S.settings.recent && typeof S.settings.recent === "object")) S.settings.recent = {};
  const all = S.settings.recent;
  all[key] = { n: String(file.name).slice(0, 120), p: d.pages, t: Date.now() };
  const keep = recentList().slice(0, RECENT_KEPT).map(r => r.key);
  for (const k of Object.keys(all)) if (!keep.includes(k)) delete all[k];
  keepSettings();
  return recentWork = recentWork.then(() => copyRecent(file, key));
}
async function copyRecent(file, key) {
  const all = S.settings.recent || {}, keep = recentList().slice(0, RECENT_KEPT).map(r => r.key);
  if (S.settings.recentCopies !== true || !all[key]) return;   // (turned off or taken away meanwhile)
  try {
    if (!recentHave) recentHave = new Set((await jget("/api/recent")).keys || []);
    // (after the book's first page: the copy is not in the way of opening it; its bytes, not the file: the Mac's web engine sent that empty)
    if (!recentHave.has(key)) { await api(`/api/recent_book?key=${key}`, { method: "POST", body: await file.arrayBuffer() }); recentHave.add(key); }
    await jpost("/api/recent_keep", { keep });
    recentHave.forEach(k => { if (!keep.includes(k)) recentHave.delete(k); });
  } catch (_) { delete all[key]; keepSettings(); }
}
async function showRecent() {
  const box = $("recentBooks"), card = $("continueCard");
  showResumeHint();
  if (S.doc || !S.settings || S.settings.recentCopies !== true) { box.hidden = card.hidden = true; return; }
  // (what is known is shown at once, not the book before it; drawn again only if the app's folder says otherwise)
  const known = recentHave && [...recentHave].sort().join();
  if (recentHave) drawRecent();
  try { await recentWork; recentHave = new Set((await jget("/api/recent")).keys || []); } catch (_) { recentHave = recentHave || new Set(); }
  if (!S.doc && S.settings.recentCopies === true && known !== [...recentHave].sort().join()) drawRecent();
}
function drawRecent() {
  const box = $("recentBooks"), card = $("continueCard");
  const list = recentList().filter(r => recentHave.has(r.key)).slice(0, RECENT_KEPT), ul = $("recentList");
  const title = r => shownName(r.name.replace(/\.[A-Za-z0-9]{1,6}$/, ""));
  const pageOf = r => { const at = S.settings.positions && S.settings.positions[r.key]; return at && at.page > 1 ? Math.min(at.page, r.pages || at.page) : 1; };
  const whereOf = r => pageOf(r) > 1 ? `صفحه‌ی ${fa(pageOf(r))} از ${fa(r.pages)}` : `${fa(r.pages)} صفحه`;
  const forget = r => {
    const del = document.createElement("button");
    del.type = "button"; del.className = "recent-del";
    del.setAttribute("aria-label", `برداشتن «${r.name}» از کتاب‌های اخیر`); del.title = "برداشتن از این فهرست";
    del.innerHTML = '<svg viewBox="0 0 24 24" aria-hidden="true" focusable="false"><path d="M7 7l10 10M17 7 7 17" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"/></svg>';
    del.onclick = () => forgetRecent(r.key);
    return del;
  };
  // the last book is the card at the top of the page; the ones before it are listed below
  const last = list.shift();
  for (const old of card.querySelectorAll(".recent-del")) old.remove();
  if (last) {
    $("continueName").textContent = title(last);
    $("continueWhere").textContent = whereOf(last);
    $("continueBar").style.width = `${last.pages > 0 ? Math.round(100 * pageOf(last) / last.pages) : 0}%`;
    $("continueOpen").setAttribute("aria-label", `ادامه‌ی خواندن «${last.name}»، ${whereOf(last)}`);
    $("continueOpen").onclick = () => openRecent(last);
    card.append(forget(last));
  }
  card.hidden = !last;
  ul.replaceChildren();
  for (const r of list) {
    const li = document.createElement("li");
    const open = document.createElement("button");
    open.type = "button"; open.className = "recent-open";
    const name = document.createElement("span");
    name.className = "recent-name"; name.textContent = title(r);
    const where = document.createElement("span");
    where.className = "recent-where";
    where.textContent = whereOf(r);
    open.append(name, where);
    open.setAttribute("aria-label", `باز کردن «${r.name}»، ${where.textContent}`);
    open.onclick = () => openRecent(r);
    li.append(open, forget(r));
    ul.append(li);
  }
  box.hidden = !list.length;
}
// With «کتاب‌های اخیر» off no book's name is kept; once a book has been read, a note says how to go on with it
// (the place is kept by the file's content, without its name) and offers the one-tap list.
function showResumeHint() {
  const hint = $("resumeHint");
  if (!hint) return;
  const read = S.settings && S.settings.positions && Object.keys(S.settings.positions).length > 0;
  hint.hidden = !!S.doc || !S.settings || S.settings.recentCopies === true || S.settings.resumeHintOff === true || !read;
}
$("resumeHide").onclick = () => { S.settings.resumeHintOff = true; keepSettings(); showResumeHint(); };
$("resumeOn").onclick = () => {
  const box = $("keepRecentBox");
  box.checked = true;
  box.dispatchEvent(new Event("change"));
};
async function openRecent(r) {
  if (S.opening) return toast(WAIT_FOR_FILE);
  let file;
  setOpening(true);  // (said at once, and no other is opened meanwhile: the copy of a large book takes a moment to be read)
  try {
    const res = await api(`/api/recent_book?key=${r.key}`);
    file = new File([await res.blob()], r.name);
  } catch (e) {
    toast("این کتاب دیگر در برنامه نیست؛ آن را دوباره انتخاب کنید.");
    return forgetRecent(r.key);
  } finally { setOpening(false); }
  await openFile(file);
}
function forgetRecent(key) {
  if (S.settings.recent) delete S.settings.recent[key];
  keepSettings();
  jpost("/api/recent_keep", { keep: recentList().map(r => r.key) }).catch(() => {}).finally(showRecent);
}
$("keepRecentBox").onchange = e => {
  S.settings.recentCopies = e.target.checked;
  if (!e.target.checked) {
    S.settings.recent = {};
    jpost("/api/recent_keep", { keep: [] }).catch(() => {});
    toast("نسخه‌های کتاب‌های اخیر پاک شد.");
  } else {
    // (who can see them is said at once: the names and copies are encrypted only with the app's lock on)
    jget("/api/lock_status").then(st => st.enabled === true, () => false).then(on => toast(on
      ? "از این به بعد، ۵ کتاب آخر در صفحه‌ی اول می‌مانند."
      : "از این به بعد، ۵ کتاب آخر در صفحه‌ی اول می‌مانند و هر کسی که برنامه را باز کند نامشان را می‌بیند. برای امنیت، «قفل برنامه» را هم روشن کنید."));
  }
  keepSettings();
  showRecent();
};
// (opts, from the listening list: key, play: read it whatever «autoPlay» says, fromStart, handover: see listening.js)
async function openFile(file, images, opts = {}) {
  if (!file) return;
  if (S.opening) return toast(WAIT_FOR_FILE);
  setOpening(true);
  let mine = true;
  const over = () => { if (mine) { mine = false; setOpening(false); } };
  try {
    await closing;
    await leaveParagraph();
    stopReading(false, opts.handover);
    clearPageImgCache();
    note(`در حال باز کردن «${file.name}»…`);
    if (!images) await verifyFileMagic(file);
    // (a PDF is read by pdf.js in its sandboxed frame; other files by the app)
    const pdf = /\.pdf$/i.test(file.name);
    let going = true;
    const d = await openingOrGivenUp(pdf ? openWithPdfjs(file)
      : isImage(file) ? openImages(images || [file], () => going)
      : file.arrayBuffer().then(body => api("/api/open?name=" + encodeURIComponent(file.name), { method: "POST", body })).then(r => r.json()),
    () => { going = false; if (pdf) resetPdfFrame(); });
    if (d.engine !== "pdfjs") resetPdfFrame();
    else if (S.doc) dropPdf(S.doc.pdf);
    if (!images && d.pages > 0) d.placeKey = placeKey(file, d);
    playlistKnow(d, file, images, opts.key);
    if (sleepTimer.untilPage) clearSleep();
    exitEditMode();
    S.doc = d; S.page = 1; S.letters = null;
    S.view = "text";
    loadLengths();
    $("fileName").textContent = bookName(d.name);
    $("welcome").hidden = true;
    $("from").value = fa(1); $("to").value = fa(d.pages);
    const langName = { en: "انگلیسی", nl: "هلندی", de: "آلمانی", fr: "فرانسوی", es: "اسپانیایی", it: "ایتالیایی", pt: "پرتغالی", tr: "ترکی", az: "ترکی آذربایجانی", azb: "ترکی آذربایجانی", pl: "لهستانی" }[d.lang] || "خارجی";
    // (the Lite download has no translator: a book in another language is said so, not read with the Farsi voice)
    if (d.hasText && d.lang !== "fa" && !d.canTranslate && d.lang !== "unknown") note(`این سند به زبان ${langName} است. نسخه‌ی سبک ترجمه ندارد و فقط متن فارسی را درست می‌خواند. برای خواندن کتاب‌های خارجی، نسخه‌ی کامل را نصب کنید.`, true);
    else if (!d.hasText) note("این سند متنی ندارد؛ احتمالاً اسکن یا تصویر است. می‌توانید صفحه‌ها را در نمای «صفحه» ببینید، اما خواندن با صدا ممکن نیست.", true);
    else if (d.scanned) note(`${fa(d.pages)} صفحه. این سند اسکن است؛ متن هر صفحه با «تشخیص متن» روی همین دستگاه خوانده می‌شود و ممکن است چند غلط داشته باشد.` + (d.canTranslate ? ` متن ${langName} است و به فارسی ترجمه می‌شود.` : ""));
    else if (d.canTranslate) note(`${fa(d.pages)} صفحه، به زبان ${langName}. متن به فارسی ترجمه می‌شود و همان خوانده می‌شود (ترجمه‌ی ماشینی، روی همین دستگاه). متن اصلی را با دکمه‌ی «ترجمه به فارسی» یا نمای «صفحه» ببینید. برای خواندن از هر جای متن، روی همان جمله بزنید.`);
    else note(`${fa(d.pages)} صفحه. برای خواندن از هر جای متن، روی همان جمله بزنید.`);
    if (!d.hasText && d.hasImages) S.view = "page";
    // (said with the spoken buttons: which book is open, and how to start)
    announce(`کتاب «${String(d.title || d.name || "").replace(/\.[A-Za-z0-9]{1,6}$/, "")}» باز شد، ${fa(d.pages)} صفحه. برای خواندن، کلید فاصله یا اینتر را بزنید.`);
    // (with the spoken buttons, the keyboard is put on «خواندن» once the page is ready, without saying it over the line above)
    if (S.settings.speakUi) { const doc = d, t = Date.now(); const wait = () => { if (S.doc !== doc || Date.now() - t > 20000) return; if ($("play").disabled) return setTimeout(wait, 200); uiSpeech.quiet = $("play"); $("play").focus(); }; setTimeout(wait, 300); }
    over();  // (the book is there: another can be opened, also while its first page is being translated)
    const place = opts.fromStart ? null : savedPlace(d);
    if (place) {
      // (a book left on its first page goes on from the same paragraph without a note about it)
      if (place.page > 1) note(`ادامه از صفحه‌ی ${fa(place.page)} از ${fa(d.pages)}، همان جایی که بار پیش رها کردید.`, false, {
        label: "از اول بخوان",
        onClick: () => { if (S.doc === d && !S.opening) { note(`${fa(d.pages)} صفحه. خواندن از اول.`); readFromTheStart(d); } },
      });
      await loadPage(place.page, opts.handover);
      if (d.hasText && (opts.play || S.settings.autoPlay) && stillOpen(d) && S.paras.length) readFrom(S.page === place.page ? Math.min(place.p, S.paras.length - 1) : 0, 0, { handover: opts.handover });
    } else {
      await readFromTheStart(d, opts);
    }
    // (the copy is made a moment later: the first sentences come first)
    if (!images && S.doc === d) setTimeout(() => keepRecent(file, d), 4000);
  } catch (e) {
    sayProblem(errorText(e, "این فایل باز نشد."));
    if (S.doc && S.view === "page") renderPageImage(); // (the book before it stays open, and its picture was put away)
  } finally { over(); }
}
/* ---------------- pdf.js, in its own sandboxed frame (as GrapheneOS's PDF Viewer) ----------------
   The frame (pdfjs/frame.html) has an origin of its own: it cannot read this page, nor make the
   app's requests (it never has the token); its policy lets it load only pdf.js's own files; it has
   no permissions. It gets a PDF's bytes and answers with text positions and pictures, which are
   treated as untrusted (text is escaped when shown; the app checks what it is sent). */
let pdfFrame = null, pdfReady = null, pdfSeq = 0, pendingPdfOpenId = 0, pdfResets = 0, pdfCount = 0;
const pdfWait = new Map();
function pdfjsFrame() {
  if (pdfReady) return pdfReady;
  pdfFrame = document.createElement("iframe");
  pdfFrame.hidden = true;
  pdfFrame.setAttribute("sandbox", "allow-scripts");
  pdfFrame.setAttribute("allow", "");
  pdfFrame.setAttribute("referrerpolicy", "no-referrer");
  pdfFrame.src = "pdfjs/frame.html";
  const frame = pdfFrame;
  pdfReady = new Promise((ok, no) => {
    const timeout = setTimeout(() => {
      if (pdfFrame === frame) resetPdfFrame(new Error("pdf.js شروع نشد."));
    }, 20000);
    frame.ready = () => {
      clearTimeout(timeout);
      frame.rejectReady = null;
      ok(frame);
    };
    frame.rejectReady = error => {
      clearTimeout(timeout);
      no(error);
    };
  });
  document.body.appendChild(pdfFrame);
  return pdfReady;
}
// The password dialog: resolves with the password, or null when it is closed (Esc, outside, «انصراف»).
function askPassword(again) {
  return new Promise(done => {
    const panel = $("pwPanel"), input = $("pwInput");
    let over = false;
    const finish = value => {
      if (over) return;
      over = true;
      obs.disconnect();
      input.value = "";
      panel.hidden = true;
      $("pwOk").onclick = null; input.onkeydown = null;
      done(value);
    };
    const obs = new MutationObserver(() => { if (panel.hidden) finish(null); });
    $("pwHint").textContent = again ? "رمز درست نیست. دوباره امتحان کنید." : "این PDF با رمز محافظت شده است. رمز را وارد کنید.";
    input.value = "";
    panel.dataset.prompts = String((+panel.dataset.prompts || 0) + 1); // (counts the prompts: the self-test answers each once)
    panel.hidden = false;
    obs.observe(panel, { attributes: true, attributeFilter: ["hidden"] });
    $("pwOk").onclick = () => finish(input.value);
    input.onkeydown = e => { if (e.key === "Enter") { e.preventDefault(); finish(input.value); } };
    input.focus();
  });
}
addEventListener("message", e => {
  if (!pdfFrame || e.source !== pdfFrame.contentWindow || e.origin !== "null") return;
  const m = e.data || {};
  if (m.ready) { if (pdfFrame.ready) pdfFrame.ready(); return; }
  if (m.needPassword) {
    if (!pendingPdfOpenId || m.id !== pendingPdfOpenId || document.body.classList.contains("locked")) return;
    const frame = pdfFrame;
    // (no time limit runs while the reader looks for the password and writes it)
    for (const w of pdfWait.values()) w.clock(false);
    askPassword(!!m.again).then(pw => {
      for (const w of pdfWait.values()) w.clock(true);
      if (pdfFrame === frame && pendingPdfOpenId === m.id) {
        if (pw == null) frame.contentWindow.postMessage({ op: "password", cancel: true }, "*");
        else if (!document.body.classList.contains("locked")) frame.contentWindow.postMessage({ op: "password", value: pw }, "*");
      }
    });
    return;
  }
  const w = pdfWait.get(m.id);
  if (!w) return;
  pdfWait.delete(m.id);
  if (m.id === pendingPdfOpenId) pendingPdfOpenId = 0;
  if (m.ok) w.ok(m.data); else w.no(new Error("pdf.js: " + String(m.error).slice(0, 200)));
});
// On the Mac pdf.js is not in a frame of this page but in a web view of its own (another process): the page asks the app,
// the app asks pdf.js. The answers are the same as the frame's.
async function pdfViewCall(msg) {
  const first = "op=" + msg.op + (msg.pdf ? "&pdf=" + msg.pdf : "") + (msg.keep ? "&keep=" + msg.keep : "") + (msg.n ? "&n=" + msg.n : "") + (msg.width ? "&width=" + Math.round(msg.width) : "") + (msg.dpi ? "&dpi=" + msg.dpi : "");
  let qs = first, body = msg.data;
  const resets = pdfResets;
  let retries = 0;
  for (;;) {
    const r = await api("/api/pdfview?" + qs, { method: "POST", body });
    if (pdfResets !== resets) throw new Error("پردازش PDF متوقف شد.");
    const kind = r.headers.get("X-Khana-Pdf");
    // (pdf.js's page went with this in its hands: the new one is asked from the beginning)
    if (kind === "again") {
      if (++retries > 3) throw new Error("پاسخ موتور PDF دریافت نشد. دوباره امتحان کنید.");
      qs = first; body = msg.data; continue;
    }
    if (kind === "password") {
      const pw = await askPassword(r.headers.get("X-Khana-Pdf-Again") === "1");
      if (pdfResets !== resets) throw new Error("پردازش PDF متوقف شد.");
      qs = "op=password&id=" + r.headers.get("X-Khana-Pdf-Id") + (pw == null ? "&cancel=1" : "");
      body = pw == null ? undefined : pw;
      continue;
    }
    if (kind === "json") return r.json();
    if (kind === "png" || kind === "jpeg") return new Blob([await r.arrayBuffer()], { type: kind === "jpeg" ? "image/jpeg" : "image/png" });
    if (kind === "gray") {
      const buf = await r.arrayBuffer(), dv = new DataView(buf);
      return { w: dv.getUint32(0, true), h: dv.getUint32(4, true), px: new Uint8Array(buf, 8) };
    }
    throw new Error("pdf.js: " + (await r.text()).slice(0, 200));
  }
}
function resetPdfFrame(error = new Error("پردازش PDF متوقف شد.")) {
  const frame = pdfFrame;
  pdfResets++;
  pdfFrame = null;
  pdfReady = null;
  pendingPdfOpenId = 0;
  if (frame) {
    frame.rejectReady?.(error);
    frame.remove();
  }
  $("pwPanel").hidden = true;
  for (const w of pdfWait.values()) w.no(error);
  pdfWait.clear();
}
async function pdfCall(msg, transfer) {
  if (window.KHANA_PDF_VIEW) return pdfViewCall(msg);
  const frame = await pdfjsFrame();
  if (frame !== pdfFrame) throw new Error("پردازش PDF متوقف شد.");
  return new Promise((ok, no) => {
    const id = ++pdfSeq;
    if (msg.op === "open") pendingPdfOpenId = id;
    const ms = msg.op === "open" ? 120000 : 45000;
    // If a hostile/corrupted PDF hangs pdf.js, tear down and recreate the isolated sandbox frame cleanly.
    let t = 0, from = 0;
    const late = () => {
      // (much later than asked for: the phone let this page stand still, out of sight, and pdf.js with it. It gets its time anew)
      if (performance.now() - from > ms + 5000) return clock(true);
      if (pdfWait.delete(id)) {
        if (pendingPdfOpenId === id) pendingPdfOpenId = 0;
        resetPdfFrame();
        no(new Error("PDF باز نشد یا بیش از حد طول کشید (سند آسیب‌دیده یا ناامن)."));
      }
    };
    const clock = on => { clearTimeout(t); from = performance.now(); if (on) t = setTimeout(late, ms); };
    clock(true);
    pdfWait.set(id, { ok: v => { clock(false); ok(v); }, no: e => { clock(false); no(e); }, clock });
    frame.contentWindow.postMessage({ ...msg, id }, "*", transfer || []);
  });
}
// pdf.js lets a PDF go: another book is open now, or this one could not be opened
function dropPdf(pdf) {
  if (pdf && (window.KHANA_PDF_VIEW || pdfFrame)) pdfCall({ op: "close", pdf }).catch(() => {});
}
async function openWithPdfjs(file) {
  if (file.size > 300 * 1024 * 1024) throw new Error("فایل خیلی بزرگ است (بیشتر از ۳۰۰ مگابایت).");
  if (window.resetPdfZoom) window.resetPdfZoom(); // Reset zoom when opening new PDF
  const buf = await file.arrayBuffer();
  // The PDF that is open now stays until this one is there. (Two very big ones are too much for a phone's memory: then it goes first.)
  const pdf = ++pdfCount, old = S.doc && S.doc.pdf, keep = old && S.doc.pdfBytes + file.size < 200 * 1024 * 1024 ? old : 0;
  try {
    const resets = pdfResets, { pages } = await pdfCall({ op: "open", pdf, keep, data: buf }, [buf]), d = await readPdf(file, pdf, pages, resets);
    Object.assign(d, { pdf, pdfBytes: file.size });
    loadPdfBookmarks(d);
    return d;
  } catch (e) {
    dropPdf(pdf);
    if (/password cancelled/.test(String(e.message))) throw new Error("این PDF با رمز محافظت شده است و باز نشد.");
    // (what pdf.js says itself is English)
    if (/^pdf\.js: [^آ-ی]*$/.test(String(e.message))) throw new Error("این PDF کامل نیست یا آسیب دیده است. شاید دانلودش ناتمام مانده باشد؛ آن را دوباره دانلود کنید.");
    throw e;
  }
}
// The text of all its pages, given to the core. (Another count of resets: «بستن» was pressed meanwhile, pdf.js was started anew, and
// the pages of this one could never be drawn. The Mac's own view does not say so itself.)
async function readPdf(file, pdf, pages, resets) {
  const out = [], hurt = [], going = () => { if (pdfResets !== resets) throw new Error("باز کردن PDF متوقف شد."); };
  for (let n = 1; n <= pages; n++) {
    going();
    // (the words every ten pages, so a screen reader is not told each page; the bar moves with every page)
    if (n === 1 || n % 10 === 0) noteProgress(`در حال خواندن «${file.name}»… صفحه‌ی ${fa(n)} از ${fa(pages)}`, (n - 1) / pages * 0.9);
    else noteProgress(null, (n - 1) / pages * 0.9);
    // (a damaged page, or one a broken download does not have, is left empty: the others are read)
    const t = await pdfCall({ op: "text", pdf, n }).catch(e => { if (hurt.push(n) === pages || pdfResets !== resets) throw e; return { w: 595, h: 842, items: [] }; });
    out.push({ w: t.w, h: t.h, images: !!t.images, items: t.items });
  }
  going();
  noteProgress(`در حال آماده کردن متن «${file.name}»…`, 0.95);
  const res = await api("/api/open_layout?name=" + encodeURIComponent(file.name), { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ pages: out }) });
  const d = await res.json();
  try { going(); } catch (e) { closing = closing.then(() => jpost("/api/close?doc=" + d.id, {})).catch(() => {}); throw e; }
  if (hurt.length) toast(hurt.length === 1 ? `صفحه‌ی ${fa(hurt[0])} این PDF آسیب دیده است و خوانده نمی‌شود.`
    : `${fa(hurt.length)} صفحه از این PDF آسیب دیده است و خوانده نمی‌شود: ${hurt.slice(0, 8).map(fa).join("، ")}${hurt.length > 8 ? "، …" : ""}`);
  return d;
}
// Load and display PDF bookmarks
async function loadPdfBookmarks(d) {
  if (!$("bookmarkBtn")) return;
  try {
    const { bookmarks } = await pdfCall({ op: "outline", pdf: d.pdf });
    if (S.doc && S.doc.pdf > d.pdf) return; // (a newer book is open)
    const list = $("bookmarkList");
    list.innerHTML = "";
    $("outlineTitle").hidden = !bookmarks || !bookmarks.length;
    if (!bookmarks || bookmarks.length === 0) {
      list.innerHTML = "<p class='hint'>این فایل نشانه‌ای ندارد.</p>";
      return;
    }
    const ul = document.createElement("ul");
    ul.className = "outline-list";
    for (const bm of bookmarks) {
      const li = document.createElement("li");
      li.style.marginRight = (bm.level || 0) * 20 + "px";
      const pageNum = bm.page | 0;
      const btn = document.createElement("button");
      btn.type = "button";
      if (pageNum >= 1) {
        btn.textContent = bm.title + " (صفحه‌ی " + fa(pageNum) + ")";
        // (1.29 deep check: was showPage with a field that does not exist and an undefined closePanel, so no bookmark worked)
        btn.onclick = () => { $("bookmarkPanel").hidden = true; if (S.doc) loadPage(Math.min(Math.max(1, pageNum), S.doc.pages)); };
      } else {
        btn.textContent = bm.title;
        btn.disabled = true;
      }
      li.appendChild(btn);
      ul.appendChild(li);
    }
    list.appendChild(ul);
  } catch (e) {
    const list = $("bookmarkList");
    list.innerHTML = "<p class='hint'>" + esc(errorText(e, "فهرست این PDF خوانده نشد.")) + "</p>";
  }
}
$("bookmarkBtn").onclick = async () => {
  const doc = S.doc;
  if (!doc) return;
  openPanel("bookmarkPanel");
  await loadMarks();
  if (S.doc !== doc) return;  // (the book was shut meanwhile)
  if (doc.engine === "pdfjs") await loadPdfBookmarks(doc);
  else { $("bookmarkList").innerHTML = ""; $("outlineTitle").hidden = true; }
};
/* ---------------- the reader's own bookmarks and notes ---------------- */
const marks = { key: "", list: [], picked: null };
async function loadMarks() {
  const key = S.doc && S.doc.placeKey;
  $("myMarks").hidden = !key;
  if (!key) return;
  if (marks.key !== key) { marks.key = ""; marks.list = []; }
  try {
    const r = await jget("/api/marks?key=" + key);
    if (!S.doc || S.doc.placeKey !== key) return;
    marks.key = key; marks.list = r.marks || [];
  } catch (e) { toast(errorText(e)); }
  showMarks();
}
function saveMarks() { return marks.key ? jpost("/api/marks?key=" + marks.key, { marks: marks.list }).catch(e => toast(errorText(e))) : null; }
function showMarks() {
  const ul = $("marksList");
  ul.innerHTML = "";
  $("marksExport").hidden = !marks.list.length;
  if (isAndroidShell()) $("marksExport").textContent = "کپی فهرست";
  marks.list.forEach(m => {
    const li = document.createElement("li");
    const go = document.createElement("button");
    go.type = "button"; go.className = "mark-go";
    go.textContent = "صفحه‌ی " + fa(m.page) + (m.text ? " — " + m.text.slice(0, 90) : "");
    go.setAttribute("aria-label", "نشانه‌ی صفحه‌ی " + fa(m.page) + (m.note ? "، با یادداشت" : "") + ": " + String(m.text || "").slice(0, 120));
    go.onclick = async () => {
      $("bookmarkPanel").hidden = true;
      if (!S.doc) return;
      const page = Math.min(Math.max(1, m.page), S.doc.pages);
      // (someone listening, or reading already: from the marked sentence on; otherwise the page is shown there)
      if (reader.active || (S.settings && S.settings.speakUi)) return readAt(page, m.p | 0, m.start | 0, "رفتن به نشانه…");
      await loadPage(page);
      const p = document.querySelector(`#textView p[data-i="${m.p | 0}"]`);
      if (p) p.scrollIntoView({ block: "center" });
    };
    const note = document.createElement("textarea");
    note.rows = 1; note.value = m.note || ""; note.placeholder = "یادداشت…"; note.maxLength = 2000; note.dir = "auto";
    note.setAttribute("aria-label", "یادداشت صفحه‌ی " + fa(m.page));
    note.onchange = () => { m.note = note.value; saveMarks(); };
    const del = document.createElement("button");
    del.type = "button"; del.className = "mark-del"; del.textContent = "×"; del.setAttribute("aria-label", "پاک کردن نشانه‌ی صفحه‌ی " + fa(m.page));
    del.onclick = () => { marks.list.splice(marks.list.indexOf(m), 1); saveMarks(); showMarks(); };
    li.append(go, del, note);
    ul.append(li);
  });
}
async function addMark(p, text, at = null) {
  if (!S.doc || !S.doc.placeKey) return toast("برای این متن نشانه نگه داشته نمی‌شود.");
  const page = at ? at.page : S.page, start = at ? at.start | 0 : 0;
  await loadMarks();
  if (!marks.key) return;
  const mark = { page, p, start, text: String(text || "").replace(/\s+/g, " ").trim().slice(0, 300), note: "" };
  if (marks.list.some(m => m.page === page && m.p === p && m.text === mark.text)) return toast("این نشانه از قبل هست.");
  if (marks.list.length >= 500) return toast("برای هر کتاب تا ۵۰۰ نشانه جا هست.");
  marks.list.push(mark);
  marks.list.sort((a, b) => a.page - b.page || a.p - b.p);
  await saveMarks();
  showMarks();
  toast(`نشانه گذاشته شد، صفحه‌ی ${fa(page)}. برای دیدن نشانه‌ها و نوشتن یادداشت، اینجا یا ${cmdWord()} و شیفت و دی را بزنید.`, () => $("bookmarkBtn").click());
}
// a bookmark for the sentence being read now (or the top of the page shown): the button, ⌘D, the menu
async function markHereNow() {
  if (!S.doc) return toast("اول یک کتاب را باز کنید.");
  const at = reader.active ? pieceNow() : null, doc = S.doc;
  if (at && at.p >= 0) {
    // (another page may be on the screen, and that of the sentence must be asked for)
    let paras; try { paras = await parasOfPage(at.page, () => S.doc === doc); } catch (e) { return jumpFailed(e); }
    const text = spokenSentences(paras[at.p] || "").find(s => s.start >= (at.start | 0))?.text || paras[at.p];
    return addMark(at.p | 0, text, { page: at.page, start: at.start | 0 });
  }
  addMark(0, S.paras[0]);
}
$("markHere").onclick = () => markHereNow();
// the bookmark list (⌘⇧D): how many, and the first one is where the keyboard goes
async function openMarks() {
  if (!S.doc) return toast("اول یک کتاب را باز کنید.");
  await $("bookmarkBtn").onclick();
  if (!$("bookmarkPanel").hidden) {
    const n = marks.list.length, first = $("marksList").querySelector(".mark-go");
    announce(n ? `${fa(n)} نشانه. با کلید تب یا فلش‌ها میان آن‌ها بروید و برای خواندن از آنجا اینتر را بزنید.` : `هنوز نشانه‌ای نگذاشته‌اید. هنگام خواندن، ${cmdWord()} و دی نشانه می‌گذارد.`);
    if (first) { uiSpeech.quiet = first; first.focus(); } else $("markHere").focus();
  }
}
$("marksExport").onclick = async () => {
  const head = S.doc ? "# " + S.doc.name + "\n\n" : "";
  const text = head + marks.list.map(m => {
    const quote = String(m.text || "").split("\n").map(l => "> " + l).join("\n");
    return "## صفحه‌ی " + fa(m.page) + "\n\n" + quote + (m.note ? "\n\n**یادداشت:** " + m.note : "");
  }).join("\n\n---\n\n") + "\n";
  if (isAndroidShell()) {
    try { await api("/api/clip", { method: "POST", body: text }); toast("فهرست یادداشت‌ها کپی شد؛ آن را در برنامه‌ی دیگری بچسبانید."); } catch (e) { toast(errorText(e)); }
    return;
  }
  try {
    await jpost("/api/marks_export", { text, name: S.doc ? S.doc.name : "" });
    toast("فهرست یادداشت‌ها در پوشه‌ی Downloads ذخیره شد.");
  } catch (e) { toast(errorText(e)); }
};
// ---- the words of the page: hard ones with a meaning, doubtful ones of a scan, and the ones heard wrong ----
const pageWords = { key: "", hard: [], doubt: [], timer: 0 };
const wordsKey = () => S.doc ? S.doc.id + "|" + S.page + "|" + (S.paras || []).join("\n") : "";
const wordEnds = (from, word) => from + Math.max(1, word.length);
function markWords() {
  if (S.editing) return;
  const box = $("textView");
  box.querySelectorAll(".w.hard, .w.doubt").forEach(w => w.classList.remove("hard", "doubt"));
  if (!S.settings.wordMarks || pageWords.key !== wordsKey()) return;
  for (const kind of ["hard", "doubt"]) for (const x of pageWords[kind]) {
    const span = box.querySelector(`p[data-i="${x.p}"] .w[data-s="${x.s}"]`);
    if (span) span.classList.add(kind);
  }
}
// (asked a moment after the page is drawn, so nothing waits for it)
function wantPageWords() {
  clearTimeout(pageWords.timer);
  if (pageWords.key && pageWords.key === wordsKey()) return markWords();
  pageWords.timer = setTimeout(() => loadPageWords().catch(() => {}), 350);
}
async function loadPageWords() {
  const key = wordsKey();
  if (!key || key === pageWords.key) return;
  const r = await jpost(`/api/words?doc=${S.doc.id}&n=${S.page}`, { paras: S.paras, translated: translating() });
  if (key !== wordsKey()) return;
  Object.assign(pageWords, { key, hard: r.hard || [], doubt: r.doubt || [] });
  markWords();
}
function wordRow(word, below, buttons) {
  const li = document.createElement("li"), text = document.createElement("div"), b = document.createElement("b"), p = document.createElement("p"), row = document.createElement("div");
  b.textContent = word; p.textContent = below; row.className = "inline"; text.append(b, p);
  for (const [label, name, run] of buttons) {
    const x = document.createElement("button");
    x.type = "button"; x.textContent = label; x.setAttribute("aria-label", name); x.onclick = () => run(x);
    row.append(x);
  }
  li.append(text, row);
  return li;
}
const sentenceAt = (p, at) => (spokenSentences(S.paras[p] || "").filter(s => s.start <= at).pop() || { text: S.paras[p] || "" }).text.trim();
function showPageWords() {
  const { hard, doubt } = pageWords;
  $("hardList").replaceChildren(...hard.map(x => wordRow(x.shown, x.meaning, [["شنیدن", `شنیدن معنی «${x.shown}»`, b => sayWord(x.shown + ": " + x.meaning, "", b)]])));
  $("hardNone").hidden = !!hard.length;
  $("doubtBox").hidden = !doubt.length;
  $("doubtList").replaceChildren(...doubt.map(x => wordRow(x.word, sentenceAt(x.p, x.s), [["اصلاح", `اصلاح «${x.word}»`, () => { $("wordsPanel").hidden = true; openWordEditor(x.word); }]])));
}
async function openWords(word) {
  const doc = S.doc;
  stopReading();
  await loadPageWords().catch(e => toast(errorText(e)));
  if (pageWords.key !== wordsKey()) Object.assign(pageWords, { key: "", hard: [], doubt: [] });
  showPageWords(); await loadMisread();
  if (!doc || S.doc !== doc) return;
  openPanel("wordsPanel");
  const at = word ? pageWords.hard.findIndex(x => x.word === word) : -1;
  if (at >= 0) { const li = $("hardList").children[at]; li.scrollIntoView({ block: "center" }); li.querySelector("button").focus({ preventScroll: true }); }
}
$("wordsBtn").onclick = () => openWords();
$("wordMarks").onchange = e => { setSetting("wordMarks", e.target.checked); markWords(); };

const misread = { list: [], pick: null, resume: false };
async function loadMisread() {
  try { misread.list = (await jget("/api/misread")).words || []; } catch (e) { misread.list = []; toast(errorText(e)); }
  showMisread();
}
const saveMisread = () => jpost("/api/misread", { words: misread.list });
function showMisread() {
  $("misNone").hidden = !!misread.list.length; $("misTools").hidden = !misread.list.length;
  $("misList").replaceChildren(...misread.list.map(m => wordRow(m.word, m.text, [
    ["درست کردن تلفظ", `درست کردن تلفظ «${m.word}»`, () => { $("wordsPanel").hidden = true; openPronunciation(m.word); }],
    ["حذف", `حذف «${m.word}» از فهرست`, async () => { misread.list.splice(misread.list.indexOf(m), 1); showMisread(); try { await saveMisread(); } catch (e) { toast(errorText(e)); } ($("misList").querySelector("button") || $("wordsPanel").querySelector("[data-close]")).focus(); }]])));
}
// the sentence being read and the one before it: a mistake is noticed a moment after it was said
async function openMisread() {
  const at = pieceNow(), doc = S.doc;
  if (!doc || !at || !(at.p >= 0)) return toast("اول «خواندن» را بزنید.");
  misread.resume = reader.active && !reader.paused;
  if (misread.resume) $("play").click();
  const paras = await parasOfPage(at.page, () => S.doc === doc), all = spokenSentences(paras[at.p] || "");
  const now = Math.max(0, all.findLastIndex(s => s.start <= (at.start | 0))), shown = all.slice(Math.max(0, now - 1), now + 1);
  if (!shown.length && at.p > 0) shown.push(...spokenSentences(paras[at.p - 1] || "").slice(-1));
  misread.pick = null; $("misSave").disabled = $("misFix").disabled = true;
  $("misWords").replaceChildren(...shown.map(s => {
    const line = document.createElement("p");
    for (const w of s.text.trim().split(/\s+/)) {
      const word = stripWordPunct(w);
      if (!word) continue;
      const b = document.createElement("button");
      b.type = "button"; b.textContent = word; b.setAttribute("aria-pressed", "false");
      b.onclick = () => {
        $("misWords").querySelectorAll("button").forEach(x => x.setAttribute("aria-pressed", String(x === b)));
        misread.pick = { word, text: s.text.trim().slice(0, 300) }; $("misSave").disabled = $("misFix").disabled = false;
      };
      line.append(b);
    }
    return line;
  }));
  openPanel("misPanel");
}
$("misreadBtn").onclick = () => openMisread().catch(e => {
  jumpFailed(e);
  if (misread.resume && reader.active && reader.paused) $("play").click();
  misread.resume = false;
});
async function keepMisread() {
  const m = misread.pick;
  await loadMisread();
  if (misread.list.some(x => x.word === m.word && x.text === m.text)) return;
  if (misread.list.length >= 300) throw new Error("فهرست پر است. چند کلمه‌ی قدیمی را حذف کنید.");
  misread.list.push(m);
  await saveMisread();
}
$("misSave").onclick = async () => {
  try { await keepMisread(); $("misPanel").hidden = true; toast(`«${misread.pick.word}» در فهرست ماند.`); } catch (e) { toast(errorText(e)); }
};
$("misFix").onclick = async () => {
  try { await keepMisread(); } catch (e) { toast(errorText(e)); }
  misread.resume = false; $("misPanel").hidden = true; openPronunciation(misread.pick.word);
};
// (however it is shut, a reading that waited for it goes on)
new MutationObserver(() => {
  if (!$("misPanel").hidden || !misread.resume) return;
  misread.resume = false;
  if (reader.active && reader.paused && !document.body.classList.contains("locked")) $("play").click();
}).observe($("misPanel"), { attributes: true, attributeFilter: ["hidden"] });
$("misCopy").onclick = async () => {
  const text = "کلمه‌هایی که کتاب‌خوان غلط خواند:\n\n" + misread.list.map(m => `${m.word}\n${m.text}`).join("\n\n") + "\n";
  try {
    await api("/api/clip", { method: "POST", body: text });
  } catch (e) {
    if (isAndroidShell() || !e || e.locked || e.status !== 404) {
      return toast(errorText(e, "کپی انجام نشد."));
    }
    try { await navigator.clipboard.writeText(text); } catch (x) { return toast(x.message); }
  }
  toast("فهرست کپی شد. جمله‌ها از کتاب شماست؛ پیش از فرستادن نگاهشان کنید.");
};
$("misClear").onclick = async () => {
  if (!await askConfirm("همه‌ی کلمه‌های این فهرست پاک شود؟")) return;
  misread.list = []; showMisread();
  try { await saveMisread(); toast("فهرست پاک شد."); } catch (e) { toast(errorText(e)); }
};
$("meanChip").addEventListener("pointerdown", e => e.preventDefault());
$("meanChip").onclick = () => { const w = $("meanChip").dataset.word; $("meanChip").hidden = true; getSelection().removeAllRanges(); openWords(w); };

let chipTimer;
document.addEventListener("selectionchange", () => {
  clearTimeout(chipTimer);
  chipTimer = setTimeout(() => {
    const sel = getSelection();
    const node = sel && !sel.isCollapsed ? sel.anchorNode : null;
    const p = node && (node.nodeType === 1 ? node : node.parentElement).closest("#textView p[data-i]");
    if (p && S.doc && S.doc.placeKey && !S.editing) {
      // (a long press picks one word: the mark keeps the whole sentence around it)
      const i = +p.dataset.i, word = (node.nodeType === 1 ? node : node.parentElement).closest(".w[data-s]");
      const sent = word && spokenSentences(S.paras[i] || "").filter(s => s.start <= +word.dataset.s).pop();
      marks.picked = { p: i, text: sel.toString().trim().length > 15 ? sel.toString() : (sent ? sent.text : S.paras[i]) };
      $("markChip").hidden = false;
      const hard = word && pageWords.key === wordsKey() && pageWords.hard.find(x => x.p === i && +word.dataset.s >= x.s && +word.dataset.s < wordEnds(x.s, x.word))
        || word && pageWords.hard.find(x => x.word === stripWordPunct(word.textContent));
      $("meanChip").hidden = !hard;
      if (hard) { $("meanChip").textContent = `معنی «${hard.shown}»`; $("meanChip").dataset.word = hard.word; }
    } else {
      if (!$("markChip").matches(":active")) $("markChip").hidden = true;
      if (!$("meanChip").matches(":active")) $("meanChip").hidden = true;
    }
  }, 250);
});
$("markChip").addEventListener("pointerdown", e => e.preventDefault());
$("markChip").onclick = () => {
  $("markChip").hidden = true;
  if (marks.picked) addMark(marks.picked.p, marks.picked.text);
  getSelection().removeAllRanges();
};
// a scanned page, drawn grey at 250 dpi by pdf.js, for the app's text recognition
const picturesGiven = new Map();
function givePicture(n, docId = S.doc && S.doc.id) {
  const key = docId + "|" + n;
  if (!picturesGiven.has(key)) {
    const p = (async () => {
      if (!S.doc || S.doc.id !== docId) throw new Error("سند تغییر کرده است.");
      const g = await pdfCall({ op: "gray", pdf: S.doc.pdf, n, dpi: 250 });
      if (!S.doc || S.doc.id !== docId) throw new Error("سند تغییر کرده است.");
      const body = new Uint8Array(8 + g.px.length), dv = new DataView(body.buffer);
      dv.setUint32(0, g.w, true); dv.setUint32(4, g.h, true); body.set(g.px instanceof Uint8Array ? g.px : new Uint8Array(g.px.buffer || g.px), 8);
      await api(`/api/page_picture?doc=${docId}&n=${n}`, { method: "POST", body: body.buffer });
    })();
    p.catch(() => picturesGiven.delete(key));
    picturesGiven.set(key, p);
  }
  return picturesGiven.get(key);
}

// a note with a thin bar under it, for a wait that can be measured (opening a long PDF); text null: only the bar moves
function noteProgress(text, fraction) {
  const width = Math.round(Math.max(0.02, Math.min(1, fraction)) * 100) + "%";
  let fill = $("note").querySelector(".note-bar > i");
  if (text !== null || !fill) {
    note(text ?? $("note").textContent);
    const bar = document.createElement("div");
    bar.className = "note-bar";
    bar.setAttribute("aria-hidden", "true");
    fill = document.createElement("i");
    bar.append(fill);
    $("note").append(bar);
  }
  fill.style.width = width;
}
function note(text, warn, action) {
  const n = $("note");
  n.replaceChildren(document.createTextNode(String(text ?? "")));
  if (action && action.label) {
    n.appendChild(document.createTextNode(" "));
    const b = document.createElement("button");
    b.type = "button";
    if (action.id) b.id = action.id;
    b.textContent = action.label;
    if (action.onClick) b.onclick = action.onClick;
    n.appendChild(b);
  }
  n.hidden = false;
  n.classList.toggle("warn", !!warn);
}
// What is wrong with a file, where the reader sees it: a note stands above the book's text, but on the start page under everything
// else, off the screen (nothing seemed to happen).
function sayProblem(text) {
  if (S.doc) note(text, true); else $("note").hidden = true;
  toast(text);
}
$("fileInput").onchange = e => {
  ensureAudio();
  const fs = [...e.target.files];
  // (several pictures together are the pages of one document)
  if (fs.length > 1 && fs.every(isImage)) openFile(fs[0], fs); else openFile(fs[0]);
  e.target.value = "";
};
let dragDepth = 0;
addEventListener("dragenter", e => { if (document.body.classList.contains("locked")) return; if ([...e.dataTransfer.types].includes("Files")) { dragDepth++; $("drop").hidden = false; } });
addEventListener("dragleave", () => { if (--dragDepth <= 0) { dragDepth = 0; $("drop").hidden = true; } });
addEventListener("dragover", e => e.preventDefault());
addEventListener("drop", e => {
  e.preventDefault(); dragDepth = 0; $("drop").hidden = true;
  if (document.body.classList.contains("locked")) return;
  ensureAudio();
  const fs = [...e.dataTransfer.files];
  if (fs.length > 1 && fs.every(isImage)) openFile(fs[0], fs); else openFile(fs[0]);
});

/* ---------------- a file from another app ----------------
   «Open With» and the Dock on the Mac, the first argument on Windows (src/opened.rs), «باز کردن با» and «هم‌رسانی» on Android
   (Opened.kt). The app keeps the file until this page asks for it, and gives it once: a line of JSON, then the bytes. This page
   names no address. While the app is locked the answer is no, and the file waits for the password. */
const opened = { started: false, waiting: true, busy: false };
const OPENED_PROBLEMS = {
  size: "فایل خیلی بزرگ است (بیشتر از ۳۰۰ مگابایت).",
  read: "این فایل خوانده نشد؛ شاید بزرگ‌تر از ۳۰۰ مگابایت است یا برنامه‌ی دیگر آن را نداد. آن را روی دستگاه ذخیره کنید و از داخل کتاب‌خوان باز کنید.",
  nofile: "کتاب‌خوان از برنامه‌های دیگر فقط فایل می‌گیرد، نه متن و نشانی اینترنتی.",
};
const appLocked = () => document.body.classList.contains("locked");
// (work in a window that would be lost with it: a question, a word being corrected, a password, a recording)
const halfDone = () => !!(document.querySelector(".confirm-back, #wordPanel:not([hidden]), #pronPanel:not([hidden]), #lockForm:not([hidden])") || rec || sttRec || sttBusy);
// (the app says so when a file comes; the page asks by itself when it has started and after the lock)
window.khanaOpened = () => { opened.waiting = true; takeOpened(); };
async function takeOpened() {
  if (!opened.started || opened.busy) return;
  opened.busy = true;
  try {
    while (opened.waiting && !appLocked()) {
      opened.waiting = false;
      const files = await askOpened();
      if (!files) continue;
      let told = false;
      while (appLocked() || S.opening || halfDone()) {
        if (!told && !appLocked() && halfDone()) { told = true; toast("فایلی از برنامه‌ی دیگر رسید. کار این پنجره را تمام کنید یا آن را ببندید تا باز شود."); }
        await sleep(300);
      }
      if (opened.waiting) continue;  // (a newer file has come meanwhile)
      await leaveParagraph();
      if (document.activeElement) document.activeElement.blur();  // (a note being written is saved)
      while (window.khanaBack());  // (menus and windows are closed)
      ensureAudio();
      openFile(files[0], files.length > 1 ? files : undefined);
      while (S.opening) await sleep(100);
    }
  } finally { opened.busy = false; }
}
// The files that wait, or null: nothing waits, the app is locked, or what is wrong was said
async function askOpened() {
  const stop = new AbortController();
  let mine = false, problem = "";
  // (another app may be slow, or never answer: the reader can stop waiting)
  const slow = setTimeout(() => {
    if (S.opening || appLocked()) return;
    mine = true;
    setOpening(true);
    note("در حال گرفتن فایل از برنامه‌ی دیگر…", false, { label: "انصراف", onClick: () => { problem = "stopped"; stop.abort(); } });
  }, 200);
  const limit = setTimeout(() => stop.abort(), 5 * 60000);
  try {
    const all = await (await api("/api/opened", { method: "POST", signal: stop.signal })).blob();
    const head = new Uint8Array(await all.slice(0, 65536).arrayBuffer()), end = head.indexOf(10);
    const line = JSON.parse(new TextDecoder().decode(head.slice(0, end)));
    if (line.files) {
      let at = end + 1;
      const files = line.files.map(f => {
        const from = at;
        at = f.size === undefined ? all.size : at + f.size;  // (Android gives one file and not its size: it is the rest)
        return new File([all.slice(from, at)], f.name);
      });
      return files.length ? files : null;
    }
    problem = line.problem;
  } catch (e) {
    if (appLocked()) { opened.waiting = true; return null; }
    problem = problem || "read";
  } finally {
    clearTimeout(slow); clearTimeout(limit);
    if (mine) { setOpening(false); $("note").hidden = true; }
  }
  if (OPENED_PROBLEMS[problem]) sayProblem(OPENED_PROBLEMS[problem]);
  return null;
}

/* ---------------- pages ---------------- */
const pageCache = new Map();  // "page|rev|yeh|tr" -> Promise<paragraphs>
const translating = () => !!(S.doc && S.doc.canTranslate && S.settings.translate && !S.doc.isFinglish);
// A page request; a scanned page of a pdf.js document is first drawn by pdf.js and read with OCR.
async function pageReq(url, n, docId = S.doc && S.doc.id) {
  let r = await jget(url);
  // (asked once more if it did not arrive; an answer without a text must not be kept as the page's text)
  for (let k = 0; r.needsPicture && k < 2; k++) { if (k) picturesGiven.delete(docId + "|" + n); await givePicture(n, docId); r = await jget(url); }
  if (r.needsPicture) throw new Error("تصویر این صفحه آماده نشد.");
  // (a scan's language is known only once a page has been read: the translation buttons come then, and the page with them)
  if (S.doc && S.doc.id === docId && r.lang && !S.doc.isFinglish && (r.lang !== S.doc.lang || r.canTranslate !== S.doc.canTranslate)) {
    const before = translating();
    S.doc.lang = r.lang; S.doc.canTranslate = r.canTranslate;
    syncChrome();
    if (translating() !== before) setTimeout(() => { if (S.doc && S.doc.id === docId) loadPage(S.page, true); }, 0);
  }
  return r;
}
let sourceSeq = 0;
$("sourceBtn").onclick = async () => {
  if (!S.doc) return;
  const docId = S.doc.id, n = S.page, seq = ++sourceSeq;
  openPanel("sourcePanel");
  const box = $("sourceText");
  box.lang = S.doc.lang || "und";
  box.textContent = "در حال آماده کردن متن اصلی…";
  box.setAttribute("aria-busy", "true");
  try {
    const r = await pageReq(`/api/page?doc=${docId}&n=${n}&rev=${!!S.settings.reversed}&yeh=${!!S.settings.persianYeh}&tr=false`, n, docId);
    if (seq !== sourceSeq) return;
    box.textContent = S.doc && S.doc.id === docId && S.page === n
      ? (r.paragraphs.join("\n\n") || "این صفحه متن قابل استخراج ندارد.")
      : "سند یا صفحه تغییر کرده است؛ این پنجره را ببندید و دوباره باز کنید.";
  } catch (e) {
    if (seq === sourceSeq) box.textContent = "متن اصلی باز نشد: " + errorText(e, "دوباره امتحان کنید.");
  } finally {
    if (seq === sourceSeq) box.setAttribute("aria-busy", "false");
  }
};
const pageBoxesMap = new Map(); // "docId|page" -> { w, h, paras: [[[x0,top,x1,bot,rtl], ...], ...] }
function getParas(n) {
  if (!S.doc) return Promise.reject(new Error("skipped"));  // (the book was shut meanwhile)
  const s = S.settings, tr = translating(), key = `${S.doc.id}|${n}|${!!s.reversed}|${!!s.persianYeh}|${tr}`;
  if (!pageCache.has(key)) {
    const docId = S.doc.id;
    const p = pageReq(`/api/page?doc=${docId}&n=${n}&rev=${!!s.reversed}&yeh=${!!s.persianYeh}&tr=${tr}`, n).then(r => {
      if (r && r.boxes) pageBoxesMap.set(`${docId}|${n}`, r.boxes);
      if (r && Array.isArray(r.ocrLines)) {
        const lines = r.ocrLines.flatMap(([str, x0, top, x1, bot]) => {
          const rtl = /\p{Script=Arabic}/u.test(str);
          return buildPageLines(1000, 1000, [[str, x0 * 1000, top * 1000, x1 * 1000, bot * 1000, (bot - top) * 1000, rtl]]).lines;
        }).sort((a, b) => a.top - b.top || b.x1 - a.x1);
        pdfBoxes.set(`${docId}|${n}`, { w: 1000, h: 1000, lines, lineOnly: true });
      }
      return r.paragraphs;
    });
    p.catch(() => pageCache.delete(key));
    pageCache.set(key, p);
  }
  return pageCache.get(key);
}
// A page being translated comes a few paragraphs at a time: {paragraphs, done}. A finished page
// goes into the cache like any other.
async function pageSoFar(n) {
  if (!S.doc) throw new Error("skipped");
  const s = S.settings, docId = S.doc.id, key = `${docId}|${n}|${!!s.reversed}|${!!s.persianYeh}|true`;
  if (pageCache.has(key)) return { paragraphs: await pageCache.get(key), done: true };
  const gen = editGen;
  const r = await pageReq(`/api/page?doc=${docId}&n=${n}&rev=${!!s.reversed}&yeh=${!!s.persianYeh}&tr=true&partial=1`, n);
  if (r && r.boxes) pageBoxesMap.set(`${docId}|${n}`, r.boxes);
  // (a page asked before a correction was made is not kept: it has the old words)
  if (r.done && gen === editGen) pageCache.set(key, Promise.resolve(r.paragraphs));
  return r;
}
// the visible page gets the paragraphs translated since it was shown
function growPage(n, paras, done) {
  if (S.page !== n) return;
  const from = S.paras.length;
  if (paras.length > from) { S.paras = paras; appendText(from); }
  if (done && !S.pageDone) { S.pageDone = true; const m = $("trMore"); if (m) m.remove(); }
}
async function followPage(n, seq) {
  while (seq === S.loadSeq && !S.pageDone) {
    await sleep(600);
    if (seq !== S.loadSeq) return;
    const r = await pageSoFar(n);
    if (r && seq === S.loadSeq) {
      growPage(n, r.paragraphs, r.done);
      if (r.done) {
        if (!reader.active || !readingWaitText) updatePrepBanner("", -1, "", false);
      } else if (!reader.active) {
        const tot = r.total || 0;
        const pct = tot > 0 ? Math.min(99, Math.round((r.paragraphs.length / tot) * 100)) : -1;
        updatePrepBanner(tot > 0 ? `در حال ترجمه‌ی آفلاین ادامه‌ی صفحه… (${fa(r.paragraphs.length)} از ${fa(tot)} بند)` : "در حال ترجمه‌ی آفلاین ادامه‌ی صفحه…", pct, "بندهای اول آماده‌اند؛ می‌توانید همین الان خواندن را شروع کنید.", true);
      }
    }
  }
}

async function loadPage(n, keepReading) {
  if (!S.doc) return;
  n = Math.max(1, Math.min(S.doc.pages, n | 0));
  if (!keepReading) stopReading();
  // (a screen reader is told where it is; not while the app's own voice reads on into the next page)
  if (!keepReading && n !== S.page) announce(`صفحه‌ی ${fa(n)} از ${fa(S.doc.pages)}`);
  S.page = n;
  rememberPlace();
  const seq = ++S.loadSeq;
  S.paras = [];
  S.pageDone = false;
  $("play").disabled = true;
  $("textView").replaceChildren();
  $("textView").setAttribute("aria-busy", "true");
  syncChrome();
  // the page's picture needs no text: drawn at once, not after a translation that may be waiting its turn
  if (S.view === "page") renderPageImage();
  // a scanned page is read (OCR) and a foreign one translated the first time: say so meanwhile
  const waitT = setTimeout(() => { if (seq === S.loadSeq) $("textView").innerHTML = `<p class="empty">${translating() ? "در حال ترجمه‌ی این صفحه به فارسی…" : "در حال آماده کردن این صفحه…"}</p>`; }, 250);
  try {
  if (translating()) {
    // shown (and readable) from its first translated paragraphs on; the rest follows
    updatePrepBanner("در حال بارگذاری مدل و ترجمه‌ی آفلاین صفحه…", -1, "اولین بار ممکن است چند ثانیه طول بکشد؛ به‌محض ترجمه‌ی بند اول، نمایش و خواندن شروع می‌شود.", true);
    let r;
    try {
      r = await pageSoFar(n);
      while (!r.done && !r.paragraphs.length && seq === S.loadSeq) {
        const tot = r.total || 0;
        const pct = tot > 0 ? Math.min(95, Math.round((r.paragraphs.length / tot) * 100)) : -1;
        updatePrepBanner(tot > 0 ? `در حال ترجمه‌ی آفلاین صفحه… (${fa(r.paragraphs.length)} از ${fa(tot)} بند)` : "در حال بارگذاری مدل و ترجمه‌ی آفلاین صفحه…", pct, "در حال ترجمه‌ی بند اول — به‌محض آماده شدن نمایش داده می‌شود.", true);
        await sleep(400);
        r = await pageSoFar(n);
      }
    } finally { clearTimeout(waitT); }
    if (seq !== S.loadSeq) return;
    S.paras = r.paragraphs; S.pageDone = r.done;
    renderText();
    if (r.done) updatePrepBanner("", -1, "", false);
    else {
      const tot = r.total || 0;
      const pct = tot > 0 ? Math.min(99, Math.round((r.paragraphs.length / tot) * 100)) : -1;
      updatePrepBanner(tot > 0 ? `در حال ترجمه‌ی آفلاین ادامه‌ی صفحه… (${fa(r.paragraphs.length)} از ${fa(tot)} بند)` : "در حال ترجمه‌ی آفلاین ادامه‌ی صفحه…", pct, "بندهای اول آماده‌اند؛ می‌توانید همین الان خواندن را شروع کنید.", true);
    }
    if (!r.done) followPage(n, seq).catch(e => {
      if (seq !== S.loadSeq) return;
      updatePrepBanner("", -1, "", false);
      stopReading();
      note("ترجمه کامل نشد: " + errorText(e, "دوباره امتحان کنید."), true, {
        id: "retryTranslation",
        label: "تلاش دوباره",
        onClick: () => { $("note").hidden = true; loadPage(n); },
      });
      announce("ترجمه کامل نشد. دکمه‌ی تلاش دوباره در دسترس است.");
    });
    return;
  }
  const paras = await getParas(n).finally(() => clearTimeout(waitT));
  if (seq !== S.loadSeq) return;
  updatePrepBanner("", -1, "", false);
  S.paras = paras; S.pageDone = true;
  renderText();
  } catch (e) {
    if (seq !== S.loadSeq) return;
    S.paras = []; S.pageDone = false;
    $("textView").textContent = "متن این صفحه آماده نشد: " + errorText(e, "دوباره امتحان کنید.");
    const retry = document.createElement("button");
    retry.type = "button"; retry.textContent = "تلاش دوباره";
    retry.onclick = () => loadPage(n);
    $("textView").append(retry);
    announce("متن این صفحه آماده نشد. می‌توانید دوباره تلاش کنید.");
  } finally {
    clearTimeout(waitT);
    if (seq === S.loadSeq) $("textView").setAttribute("aria-busy", "false");
  }
}
function showPage(n, paras, done = true) {  // switch the visible page while reading continues
  const f = $("readProgressFill"); if (f && S.doc && S.doc.pages > 0) f.style.width = Math.min(100, Math.max(0, (n / S.doc.pages) * 100)).toFixed(1) + "%";
  if (typeof reader !== "undefined" && reader.pendingTarget && reader.pendingTarget.page !== n && window.clearPendingStart) window.clearPendingStart();
  S.page = n; S.paras = paras; S.pageDone = done; S.loadSeq++;
  rememberPlace();
  syncChrome(); renderText();
  if (S.view === "page") renderPageImage();
}
// every word is its own span (data-s = its offset in the paragraph) so reading can light it up
function highlightTok(tok, re, found) {
  if (!re) return esc(tok);
  re.lastIndex = 0;
  let out = "", last = 0, m;
  while ((m = re.exec(tok)) !== null) {
    if (m[0].length === 0) { re.lastIndex++; continue; }
    if (m.index > last) out += esc(tok.slice(last, m.index));
    found();
    out += `<mark>${esc(m[0])}</mark>`;
    last = m.index + m[0].length;
  }
  if (last < tok.length) out += esc(tok.slice(last));
  return out;
}
function paraHtml(p, i, re, found) {
  // Use the same sentence boundaries as read-aloud, keeping original UTF-16 word offsets.
  const lines = !!(S.settings && S.settings.sentenceLines);
  const segments = lines ? spokenSentences(p) : [{start: 0, text: p}];
  const h = segments.map((segment, index) => {
    const text = lines ? segment.text.replace(/\s+$/, "") : segment.text;
    const html = text.replace(/\S+|\s+/g, (tok, off) => {
      if (/^\s/.test(tok)) return tok;
      const w = highlightTok(tok, re, found);
      return `<span class="w" data-s="${segment.start + off}">${w}</span>`;
    });
    return (index ? "<br>" : "") + html;
  }).join("");
  return `<p dir="auto" data-i="${i}" tabindex="${i === 0 ? 0 : -1}" aria-keyshortcuts="Enter" ${paraHint()}>${h}</p>`;
}
const moreNote = () => S.pageDone === false ? '<p class="empty" id="trMore">در حال ترجمه‌ی ادامه‌ی این صفحه…</p>' : "";
// (not on a phone: TalkBack would say a hint before every paragraph's words; the line above the page says it once)
const paraHint = () => isAndroidShell() ? "" : 'title="کلیک یا Enter: خواندن از این بند"';
// paragraphs from `from` on were added (a page still being translated): add them, keep the rest
function appendText(from) {
  $("play").disabled = !S.paras.length;
  const box = $("textView"), q = $("q").value.trim();
  if (q || box.querySelectorAll("p[data-i]").length !== from) return renderText();
  const html = S.paras.slice(from).map((p, k) => paraHtml(p, from + k, null, () => {})).join("");
  const more = $("trMore");
  if (more) more.insertAdjacentHTML("beforebegin", html); else box.insertAdjacentHTML("beforeend", html + moreNote());
  wantPageWords();
}
function renderText(preservePosition = false) {
  $("play").disabled = !S.paras.length;
  const box = $("textView");
  box.lang = translating() ? "fa" : (S.doc && S.doc.lang || "fa");
  const focused = box.contains(document.activeElement) && document.activeElement.closest("p[data-i]");
  const focusedIndex = focused ? Number(focused.dataset.i) : null;
  const q = $("q").value.trim();
  let count = 0;
  if (!S.paras.length) {
    box.innerHTML = '<p class="empty">این صفحه متنی ندارد.</p>';
  } else {
    const re = q ? new RegExp(reEsc(q), "g") : null;
    box.innerHTML = S.paras.map((p, i) => paraHtml(p, i, re, () => count++)).join("") + moreNote();
  }
  $("count").textContent = q ? (count ? fa(count) + " مورد" : "پیدا نشد") : "";
  const first = box.querySelector("mark");
  if (first) { first.classList.add("cur"); if (!preservePosition) first.scrollIntoView({ block: "center" }); }
  reader.shownWord = null;
  armParagraphs();
  wantPageWords();
  if (focusedIndex !== null) {
    const next = box.querySelector(`p[data-i="${focusedIndex}"]`);
    if (next) {
      if (!S.editing) box.querySelectorAll("p[data-i]").forEach(p => p.tabIndex = p === next ? 0 : -1);
      next.focus({ preventScroll: preservePosition });
    }
  }
}
const pdfBoxes = new Map();
function normBoxText(s) {
  let t = String(s || "");
  try { t = t.normalize("NFKC"); } catch (_) {}
  return t.toLowerCase()
    .replace(/[\u0640\u064B-\u065F\u0670\u200c\u200d\u200e\u200f]/g, "")
    .replace(/[يی]/g, "ی").replace(/[كک]/g, "ک").replace(/[أإآ]/g, "ا").replace(/[ۀة]/g, "ه")
    .replace(/[^\p{L}\p{N}\s]/gu, " ").replace(/\s+/g, " ").trim();
}
function revStr(s) { return [...s].reverse().join(""); }
function buildPageLines(w, h, items) {
  const clean = (items || []).filter(it => it && typeof it[0] === "string" && it[0].trim() && !/^[─_—\-]+$/.test(it[0].trim()));
  const lines = [];
  for (const it of clean) {
    const [str, x0, top, x1, bot, size, rtl] = it;
    const mid = (top + bot) * 0.5;
    let line = lines.find(l => Math.abs(l.mid - mid) <= Math.max(4, Math.min(l.size, size) * 0.55));
    if (!line) {
      line = { x0, top, x1, bot, mid, size, rtl: !!rtl, items: [] };
      lines.push(line);
    }
    line.x0 = Math.min(line.x0, x0);
    line.x1 = Math.max(line.x1, x1);
    line.top = Math.min(line.top, top);
    line.bot = Math.max(line.bot, bot);
    if (rtl) line.rtl = true;
    line.items.push({ str, x0, top, x1, bot, size });
  }
  lines.sort((a, b) => a.top - b.top);
  for (const l of lines) {
    // Sort PDF spans in natural reading order (right-to-left for Persian/Arabic, left-to-right for Latin)
    l.items.sort((a, b) => l.rtl ? (b.x1 - a.x1) : (a.x0 - b.x0));
    // Reconstruct accurate per-word boxes: merge tiny-gap glyph fragments & proportionally split multi-word spans
    const rawWords = [];
    for (const it of l.items) {
      const s = it.str;
      const parts = [];
      let m;
      const re = /\S+/g;
      while ((m = re.exec(s)) !== null) parts.push({ text: m[0], start: m.index, end: m.index + m[0].length });
      if (!parts.length) continue;
      const spanW = Math.max(1, it.x1 - it.x0);
      const totalLen = Math.max(1, s.length);
      for (const p of parts) {
        let wx0, wx1;
        if (parts.length === 1) {
          wx0 = it.x0; wx1 = it.x1;
        } else if (l.rtl) {
          wx1 = it.x1 - (p.start / totalLen) * spanW;
          wx0 = it.x1 - (p.end / totalLen) * spanW;
        } else {
          wx0 = it.x0 + (p.start / totalLen) * spanW;
          wx1 = it.x0 + (p.end / totalLen) * spanW;
        }
        rawWords.push({
          str: p.text, x0: Math.min(wx0, wx1), x1: Math.max(wx0, wx1),
          top: it.top, bot: it.bot, size: it.size || l.size,
          joinPrev: p.start === 0 && !/^\s/.test(s),
        });
      }
    }
    const words = [];
    for (const rw of rawWords) {
      const prev = words[words.length - 1];
      const gap = prev ? (l.rtl ? (prev.x0 - rw.x1) : (rw.x0 - prev.x1)) : 999;
      if (prev && rw.joinPrev && gap > -rw.size * 0.4 && gap < rw.size * 0.22) {
        prev.str += rw.str;
        prev.x0 = Math.min(prev.x0, rw.x0);
        prev.x1 = Math.max(prev.x1, rw.x1);
        prev.top = Math.min(prev.top, rw.top);
        prev.bot = Math.max(prev.bot, rw.bot);
      } else {
        words.push({ str: rw.str, x0: rw.x0, x1: rw.x1, top: rw.top, bot: rw.bot });
      }
    }
    for (const wd of words) { wd.norm = normBoxText(wd.str); wd.revNorm = wd.norm ? revStr(wd.norm) : ""; }
    l.words = words.filter(wd => wd.norm.length > 0);
    l.text = l.words.map(wd => wd.str).join(" ");
    l.norm = normBoxText(l.text);
  }
  return { w: Math.max(1, w), h: Math.max(1, h), lines: lines.filter(l => l.words.length > 0) };
}
function ensurePdfBoxes(n) {
  if (!S.doc || S.doc.engine !== "pdfjs") return null;
  const key = `${S.doc.id}|${n}`;
  const cached = pdfBoxes.get(key);
  if (cached && !cached.pending) return cached;
  if (!cached) {
    const pending = { pending: true };
    pdfBoxes.set(key, pending);
    pdfCall({ op: "text", pdf: S.doc.pdf, n }).then(t => {
      if (pdfBoxes.get(key) === pending && S.doc && S.doc.id + "|" + n === key && t) {
        pdfBoxes.set(key, buildPageLines(t.w, t.h, t.items));
      }
    }).catch(() => { if (pdfBoxes.get(key) === pending) pdfBoxes.delete(key); });
  }
  return null;
}
let lastPageHlKey = "";
let lastSentPlan = null;
let lastLineAnchor = { page: -1, para: -1, lineIdx: 0 };
window.clearPageLiveHighlight = function (resetAnchor = false) {
  lastPageHlKey = "";
  lastSentPlan = null;
  if (resetAnchor) lastLineAnchor = { page: -1, para: -1, lineIdx: 0 };
  const layer = $("pageHlLayer"), cap = $("pageLiveCaption");
  if (layer) layer.replaceChildren();
  if (cap) { cap.hidden = true; cap.replaceChildren(); }
};
function wordMatchesPdf(spokenNorm, word) {
  return !!spokenNorm && !!word && (spokenNorm === word.norm || spokenNorm === word.revNorm);
}
function pageCharBand(paraIdx, start, end) {
  let before = 0, total = 0;
  for (let i = 0; i < S.paras.length; i++) {
    const len = Math.max(12, (S.paras[i] || "").length);
    if (i < paraIdx) before += len;
    total += len;
  }
  total = Math.max(1, total);
  const pLen = Math.max(12, (S.paras[paraIdx] || "").length);
  const s0 = before / total;
  const s1 = (before + pLen) / total;
  const c0 = (before + Math.min(pLen, Math.max(0, start || 0))) / total;
  const c1 = (before + Math.min(pLen, Math.max(start || 0, end > start ? end : pLen))) / total;
  return { s0, s1, c0: Math.min(0.99, c0), c1: Math.min(1, Math.max(c0 + 0.01, c1)) };
}
function planSentenceOnPdf(box, page, paraIdx, start, end, sentText) {
  const lines = box.lines;
  const band = pageCharBand(paraIdx, start, end);
  const expectedLine = Math.min(lines.length - 1, Math.max(0, Math.floor(band.c0 * lines.length)));
  // Translated books: track strictly by character-weighted line band (never jumps between paragraphs!)
  if (translating()) {
    const startLine = Math.min(lines.length - 1, Math.max(0, Math.floor(band.c0 * lines.length)));
    const endLine = Math.min(lines.length - 1, Math.max(startLine, Math.floor(band.c1 * lines.length)));
    return { translated: true, lines: lines.slice(startLine, endLine + 1), startLine };
  }
  // Original language PDF: search ONLY within a bounded window around expectedLine / lastLineAnchor
  const rawWords = (sentText.match(/\S+/g) || []);
  const spokenNorms = rawWords.map(normBoxText);
  const meaningful = spokenNorms.filter(t => t.length >= 2);
  let bestStart = -1, bestSpan = 1, bestScore = -1, bestRatio = 0;
  const samePage = lastLineAnchor.page === page;
  const advancing = samePage && paraIdx >= lastLineAnchor.para;
  const center = advancing ? Math.round((lastLineAnchor.lineIdx + expectedLine) * 0.5) : expectedLine;
  const winLo = advancing ? Math.max(0, lastLineAnchor.lineIdx - 1) : Math.max(0, center - 8);
  const winHi = Math.min(lines.length - 1, Math.max(center + 10, winLo + 14));
  if (meaningful.length > 0) {
    for (let i = winLo; i <= winHi; i++) {
      for (let span = 1; span <= 3 && i + span <= lines.length; span++) {
        const flat = [];
        for (let k = i; k < i + span; k++) for (const wd of lines[k].words) flat.push(wd);
        let cur = 0, hits = 0;
        for (const t of meaningful) {
          for (let j = cur; j < flat.length; j++) {
            if (wordMatchesPdf(t, flat[j])) { hits++; cur = j + 1; break; }
          }
        }
        const ratio = hits / meaningful.length;
        if (ratio < 0.40) continue;
        const dist = Math.abs(i - expectedLine);
        const prox = Math.max(0, 1 - dist / Math.max(4, lines.length * 0.4));
        const sc = ratio * 1.5 - (span - 1) * 0.08 + 0.25 * prox;
        if (sc > bestScore) { bestScore = sc; bestStart = i; bestSpan = span; bestRatio = ratio; }
      }
    }
  }
  // If Persian PDF glyphs are non-extractable/custom-encoded (weak match), follow smooth monotonic line band
  if (bestStart < 0 || bestRatio < 0.40) {
    const startLine = advancing ? Math.min(lines.length - 1, Math.max(lastLineAnchor.lineIdx, expectedLine)) : expectedLine;
    const endLine = Math.min(lines.length - 1, Math.max(startLine, Math.floor(band.c1 * lines.length)));
    lastLineAnchor = { page, para: paraIdx, lineIdx: startLine };
    return { translated: true, lines: lines.slice(startLine, endLine + 1), startLine };
  }
  lastLineAnchor = { page, para: paraIdx, lineIdx: bestStart };
  const matchedLines = lines.slice(bestStart, bestStart + bestSpan);
  const flatPdf = [];
  for (let li = 0; li < matchedLines.length; li++) {
    for (const wd of matchedLines[li].words) flatPdf.push({ ...wd, line: matchedLines[li], lineIdx: li });
  }
  // Monotonic forward alignment from each spoken word index -> PDF word box
  const wordBoxes = new Array(spokenNorms.length).fill(null);
  let cursor = 0;
  for (let wi = 0; wi < spokenNorms.length; wi++) {
    const wn = spokenNorms[wi];
    if (!wn) continue;
    const lookLimit = Math.min(flatPdf.length, cursor + 6);
    for (let j = cursor; j < lookLimit; j++) {
      if (wordMatchesPdf(wn, flatPdf[j])) {
        wordBoxes[wi] = flatPdf[j];
        cursor = j + 1;
        break;
      }
    }
  }
  return { translated: false, lines: matchedLines, wordBoxes, flatPdf, startLine: bestStart };
}
window.updatePageLiveHighlight = function (page, paraIdx, start, end, wordText, fraction, wordIdx = -1, totalWords = 0) {
  const layer = $("pageHlLayer"), cap = $("pageLiveCaption"), img = $("pageImg");
  if (!layer || !cap) return;
  const srvBox = S.doc ? pageBoxesMap.get(`${S.doc.id}|${page}`) : null;
  const exactParaLines = srvBox && Array.isArray(srvBox.paras) ? srvBox.paras[paraIdx] : null;
  const hasParaText = !!(S.paras && S.paras[paraIdx]);
  if (S.view !== "page" || !S.doc || S.page !== page || paraIdx < 0 || (!hasParaText && !(exactParaLines && exactParaLines.length))) {
    window.clearPageLiveHighlight();
    return;
  }
  const paraText = (S.paras && S.paras[paraIdx]) || "";
  const sentText = (end > start ? paraText.slice(start, end) : paraText).trim();
  const rawWords = [...sentText.matchAll(/\S+/g)];
  const effIdx = wordIdx >= 0 ? Math.min(Math.max(0, wordIdx), Math.max(0, rawWords.length - 1))
    : Math.min(Math.max(0, Math.floor((fraction || 0) * rawWords.length)), Math.max(0, rawWords.length - 1));
  const currentWord = rawWords[effIdx];
  const box = ensurePdfBoxes(page);
  const alignmentKey = `${S.doc.id}|${page}|${paraIdx}|${start}|${end}|${sentText}`;
  if (box?.lines.length && lastSentPlan?.key !== alignmentKey) {
    lastSentPlan = { key: alignmentKey, ...planSentenceOnPdf(box, page, paraIdx, start, end, sentText) };
  }
  const plan = lastSentPlan?.key === alignmentKey ? lastSentPlan : null;
  const matchedWord = plan?.wordBoxes?.[effIdx];
  const imgReady = !!(img && img.naturalWidth > 0 && img.dataset.page === String(page));
  const key = `${page}|${paraIdx}|${start}|${end}|${effIdx}|${imgReady ? 1 : 0}|${srvBox ? 1 : 0}|${box ? 1 : 0}|${currentWord ? 0 : Math.round((fraction || 0) * 20)}`;
  if (key === lastPageHlKey && (layer.childElementCount > 0 || !imgReady)) return;
  lastPageHlKey = key;

  // 1) Sticky live caption pill (exact effIdx word — never shifts the PDF page image below!)
  if (sentText && rawWords.length) {
    cap.hidden = false;
    cap.replaceChildren();
    let wi = 0, lastPos = 0, m;
    const re = /\S+/g;
    while ((m = re.exec(sentText)) !== null) {
      if (m.index > lastPos) cap.append(document.createTextNode(sentText.slice(lastPos, m.index)));
      if (wi === effIdx) {
        const span = document.createElement("span");
        span.className = "page-cap-now";
        span.textContent = m[0];
        cap.append(span);
      } else {
        cap.append(document.createTextNode(m[0]));
      }
      lastPos = m.index + m[0].length;
      wi++;
    }
    if (lastPos < sentText.length) cap.append(document.createTextNode(sentText.slice(lastPos)));
  } else {
    cap.hidden = true;
  }

  // 2) Wait until the PDF page image is rendered so overlay boxes never land on a 0px unloaded stage
  layer.replaceChildren();
  if (!imgReady) return;
  const pct = (v, m) => Math.max(0, Math.min(100, (v / m) * 100)).toFixed(2) + "%";
  const addBox = (cls, x0, top, x1, bot, w, h) => {
    const d = document.createElement("div");
    d.className = cls;
    d.style.left = pct(x0 - 2, w);
    d.style.top = pct(top - 2, h);
    d.style.width = pct(Math.max(8, x1 - x0 + 4), w);
    d.style.height = pct(Math.max(10, bot - top + 4), h);
    layer.append(d);
    return d;
  };
  let focusEl = null;
  if (matchedWord && box && wordMatchesPdf(normBoxText(wordText || currentWord?.[0] || ""), matchedWord)) {
    const line = matchedWord.line;
    focusEl = addBox("page-hl-sent", line.x0, line.top, line.x1, line.bot, box.w, box.h);
    if (!box.lineOnly) {
      focusEl = addBox("page-hl-word", matchedWord.x0, matchedWord.top, matchedWord.x1, matchedWord.bot, box.w, box.h);
    }
  } else if (exactParaLines?.length && translating()) {
    // Translation has no matching source words. Mark the source paragraph.
    for (const [x0, top, x1, bot] of exactParaLines) {
      const el = addBox("page-hl-sent", x0, top, x1, bot, srvBox.w, srvBox.h);
      focusEl ||= el;
    }
  }
  if (focusEl && !reader.paused) {
    const r = focusEl.getBoundingClientRect();
    const capBot = cap.hidden ? 0 : cap.getBoundingClientRect().bottom;
    const topBound = Math.max(document.querySelector(".bar").getBoundingClientRect().bottom, capBot) + 14;
    const dockTop = $("docTools").getBoundingClientRect().top - 14;
    if (dockTop > topBound + 40 && (r.top < topBound || r.bottom > dockTop)) {
      window.scrollBy(0, r.top - (topBound + Math.max(0, dockTop - topBound - r.height) * 0.35));
    }
  }
};
const pageImgCache = new Map(); // "docId|page|w" -> objectURL (LRU up to 8 pages)
const pageImgPending = new Map();
let pageImgGen = 0;
function clearPageImgCache() {
  pageImgGen++;
  for (const url of pageImgCache.values()) { try { URL.revokeObjectURL(url); } catch (_) {} }
  pageImgCache.clear();
  pageImgPending.clear();
  const img = $("pageImg");
  if (img) { img.removeAttribute("src"); img.dataset.page = ""; img.dataset.blob = ""; }
}
function fetchPageImgUrl(id, n, w) {
  const key = `${id}|${n}|${w}`;
  if (pageImgCache.has(key)) {
    const u = pageImgCache.get(key);
    pageImgCache.delete(key);
    pageImgCache.set(key, u);
    return Promise.resolve(u);
  }
  if (pageImgPending.has(key)) return pageImgPending.get(key);
  const gen = pageImgGen;
  const p = pdfCall({ op: "render", pdf: S.doc.pdf, n, width: w }).then(blob => {
    pageImgPending.delete(key);
    if (!(blob instanceof Blob)) throw new Error("تصویر صفحه ساخته نشد.");
    const u = URL.createObjectURL(blob);
    if (gen !== pageImgGen || document.body.classList.contains("locked") || !S.doc || S.doc.id !== id) { URL.revokeObjectURL(u); return null; }
    pageImgCache.set(key, u);
    while (pageImgCache.size > 8) {
      const [oldK, oldU] = pageImgCache.entries().next().value;
      pageImgCache.delete(oldK);
      try { URL.revokeObjectURL(oldU); } catch (_) {}
    }
    return u;
  }).catch(e => { pageImgPending.delete(key); throw e; });
  pageImgPending.set(key, p);
  return p;
}
function renderPageImage() {
  const sheetW = Math.min(document.querySelector(".sheet").clientWidth || 720, 1100);
  const dpr = Math.min(devicePixelRatio || 1, 1.5);
  const w = Math.max(480, Math.min(1350, Math.round(sheetW * dpr)));
  if (S.doc && S.doc.engine === "pdfjs") {
    const n = S.page, id = S.doc.id, img = $("pageImg");
    if (!pageBoxesMap.has(`${id}|${n}`)) ensurePdfBoxes(n);
    const key = `${id}|${n}|${w}`;
    const cached = pageImgCache.get(key);
    if (cached) {
      if (img.src !== cached) img.src = cached;
      img.dataset.page = String(n);
      img.classList.remove("stale");
      if (window.refreshPageLiveHighlight) window.refreshPageLiveHighlight();
      if (n < S.doc.pages && !pageImgCache.has(`${id}|${n + 1}|${w}`)) {
        fetchPageImgUrl(id, n + 1, w).catch(() => {});
      }
      return;
    }
    if (img.dataset.page !== String(n)) { img.classList.add("stale"); window.clearPageLiveHighlight(); }
    fetchPageImgUrl(id, n, w).then(u => {
      if (!u || !S.doc || S.doc.id !== id || S.page !== n) return;
      img.onload = () => { if (S.doc && S.doc.id === id && S.page === n && window.refreshPageLiveHighlight) window.refreshPageLiveHighlight(); };
      img.src = u;
      img.dataset.page = String(n);
      img.classList.remove("stale");
      // Background prefetch of the next page so page turns & live reading flip instantaneously!
      if (n < S.doc.pages && !pageImgCache.has(`${id}|${n + 1}|${w}`)) {
        fetchPageImgUrl(id, n + 1, w).catch(() => {});
      }
    }).catch(e => { if (S.doc && S.doc.id === id && S.page === n && S.view === "page") toast(errorText(e, "تصویر این صفحه آماده نشد.")); });
  }
}
function syncChrome() {
  const has = !!S.doc;
  $("welcome").hidden = has;
  $("skipContent").href = has && S.view === "text" ? "#textView" : "#mainContent";
  // (the book's tools and the player show only with a book open, the search only over its text: app.css)
  document.body.classList.toggle("has-doc", has);
  document.body.classList.toggle("view-text", has && S.view === "text");
  document.body.classList.toggle("view-page", has && S.view === "page");
  syncWelcomeMedia();
  const logoLbl = has ? "بازگشت به صفحه‌ی آغاز" : "درباره‌ی کتاب‌خوان";
  $("aboutBtn").title = logoLbl; $("aboutBtn").setAttribute("aria-label", logoLbl);
  $("docTools").hidden = !has; $("searchRow").hidden = !has || S.view !== "text";
  if (!has) return;
  const isTypedDoc = !!S.doc.isTyped;
  if ($("closeDocBtn")) {
    const closeLbl = isTypedDoc ? "پاک کردن متن و بازگشت" : "بستن متن و بازگشت به صفحه‌ی آغاز";
    $("closeDocBtn").title = closeLbl;
    $("closeDocBtn").setAttribute("aria-label", closeLbl);
  }
  if ($("closeTextLabel")) $("closeTextLabel").textContent = isTypedDoc ? "پاک کردن متن" : "بستن کتاب";
  const pageInput = $("pageInput");
  if (document.activeElement !== pageInput || pageInput.dataset.page !== String(S.page)) {
    pageInput.value = fa(S.page);
  }
  pageInput.dataset.page = String(S.page);
  $("pageCount").textContent = fa(S.doc.pages);
  $("quickPageNumber").textContent = fa(S.page) + " از " + fa(S.doc.pages);
  $("quickPage").setAttribute("aria-label", "صفحه " + fa(S.page) + " از " + fa(S.doc.pages) + "؛ انتخاب صفحه");
  $("fileName").title = S.doc.name || "";
  $("pageInput").setAttribute("aria-label", "شماره‌ی صفحه؛ از ۱ تا " + fa(S.doc.pages));
  showBookTime();
  $("prev").disabled = $("barPrev").disabled = S.page <= 1; $("next").disabled = $("barNext").disabled = S.page >= S.doc.pages;
  $("first").disabled = S.page <= 1; $("last").disabled = S.page >= S.doc.pages;
  $("viewPage").disabled = !S.doc.hasImages;
  $("trBtn").hidden = !S.doc.canTranslate;
  $("sourceBtn").hidden = !S.doc.canTranslate;
  $("pdfBtn").hidden = !S.doc.canTranslate || /Windows/i.test(navigator.userAgent);
  $("trBtn").classList.toggle("on", translating());
  $("viewText").classList.toggle("on", S.view === "text");
  $("viewPage").classList.toggle("on", S.view === "page");
  $("viewText").setAttribute("aria-pressed", String(S.view === "text"));
  $("viewPage").setAttribute("aria-pressed", String(S.view === "page"));
  $("trBtn").setAttribute("aria-pressed", String(translating()));
  $("textView").hidden = S.view !== "text";
  $("pageView").hidden = S.view !== "page";
  $("readingTip").hidden = !S.doc.hasText || S.view !== "text";
  $("bookmarkBtn").hidden = S.doc.engine !== "pdfjs" && !S.doc.placeKey;
  $("zoomBtn").hidden = S.view !== "page" || !S.doc.hasImages;
  if (window.fitDock) window.fitDock();
}
function goToPage(n) {
  if (!S.doc || !Number.isInteger(n) || n < 1 || n > S.doc.pages || n === S.page) return;
  loadPage(n);
  scrollTo(0, 0);
}
$("first").onclick = () => goToPage(1);
$("last").onclick = () => { if (S.doc) goToPage(S.doc.pages); };
$("prev").onclick = $("barPrev").onclick = () => goToPage(S.page - 1);
$("next").onclick = $("barNext").onclick = () => goToPage(S.page + 1);
// the panel over the reading bar: page, speed, voice, sleep timer and, while reading, the sentences
function setDockPanel(open, from) {
  const was = !$("dockPanel").hidden;
  $("dockPanel").hidden = !open;
  for (const b of [$("quickPage"), $("dockMore")]) b.setAttribute("aria-expanded", String(open));
  if (!open) { if (was && from) from.focus({ preventScroll: true }); return was; }
  setDockPanel.by = from;
  if ($("moreTools")) $("moreTools").open = false;
  if ($("bookTools")) $("bookTools").open = false;
  const first = from !== $("quickPage") ? $("slower") : !$("next").disabled ? $("next") : $("prev");
  $("dockPanel").scrollTop = 0;
  first.focus({ preventScroll: true });
}
for (const id of ["quickPage", "dockMore"]) $(id).onclick = () => { const open = $("dockPanel").hidden; setDockPanel(open, $(id)); };
document.addEventListener("pointerdown", e => { if (!e.target.closest("#docTools")) setDockPanel(false); });
document.addEventListener("focusin", e => { if (!e.target.closest("#docTools")) setDockPanel(false); });
// shut by Escape or the phone's Back, without going to an unfinished page number; false: it was not open
window.khanaCloseStrip = () => {
  if ($("dockPanel").hidden) return false;
  if (document.activeElement === $("pageInput")) $("pageInput").value = fa(S.page);
  return setDockPanel(false, setDockPanel.by || $("dockMore"));
};
document.addEventListener("keydown", e => {
  if (e.key === "Escape" && window.khanaCloseStrip()) { e.preventDefault(); e.stopImmediatePropagation(); }
}, true);
const pageNumber = $("pageInput");
function commitPageNumber() {
  if (!S.doc) return;
  const number = numOf(pageNumber.value);
  const target = number >= 1 ? Math.min(number, S.doc.pages) : S.page;
  pageNumber.value = fa(target);
  goToPage(target);
}
pageNumber.onblur = commitPageNumber;
pageNumber.addEventListener("keydown", e => {
  if (e.key === "Enter") {
    e.preventDefault();
    pageNumber.blur();
  } else if (e.key === "Escape") {
    e.preventDefault();
    pageNumber.value = fa(S.page);
    pageNumber.blur();
  }
});
$("viewText").onclick = () => { S.view = "text"; if ($("moreTools")) $("moreTools").open = false; if ($("bookTools")) $("bookTools").open = false; if ($("zoomMenu")) $("zoomMenu").hidden = true; syncChrome(); };
$("trBtn").onclick = () => { setSetting("translate", !S.settings.translate); loadPage(S.page); };
$("viewPage").onclick = () => { S.view = "page"; if ($("moreTools")) $("moreTools").open = false; if ($("bookTools")) $("bookTools").open = false; window.clearPageLiveHighlight(true); syncChrome(); renderPageImage(); };
$("q").oninput = renderText;
$("q").onkeydown = e => {
  if (e.key !== "Enter") return;
  const ms = [...$("textView").querySelectorAll("mark")]; if (!ms.length) return;
  const i = ms.findIndex(m => m.classList.contains("cur"));
  if (i >= 0) ms[i].classList.remove("cur");
  const nx = ms[(i + (e.shiftKey ? ms.length - 1 : 1)) % ms.length];
  nx.classList.add("cur"); nx.scrollIntoView({ block: "center", behavior: "smooth" });
};
addEventListener("keydown", e => {
  if (e.defaultPrevented || document.body.classList.contains("locked") || document.querySelector(".panel:not([hidden])")) return;
  const command = e.metaKey || e.ctrlKey;
  if (command && !e.altKey && !e.shiftKey && e.code === "KeyO") {
    e.preventDefault(); if (!S.opening) $("fileInput").click(); return;
  }
  if (command && !e.altKey && !e.shiftKey && e.code === "KeyF" && S.doc && S.view === "text") {
    e.preventDefault(); if ($("bookTools")) $("bookTools").open = true; else $("moreTools").open = true; $("q").focus(); $("q").select(); return;
  }
  if (e.key === "F1") { e.preventDefault(); openPanel("helpPanel"); return; }
  // A focused control keeps its own Space/arrow behavior; dialogs and editable text never start playback.
  if (!S.doc || command || e.target.closest("input,select,textarea,button,a,summary,[role=button]") || e.target.isContentEditable) return;
  // Shift + arrow: one sentence on (left, as the book runs right to left) or back (right); Shift + down: this sentence again
  if (e.shiftKey && e.key === "ArrowUp" && reader.active) { e.preventDefault(); window.stepBack(); return; }
  if (e.altKey && !e.shiftKey && !e.metaKey && !e.ctrlKey && S.doc && ["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown"].includes(e.key)) {
    e.preventDefault();
    if (e.key === "ArrowRight") { if (reader.active) window.stepBack(); }
    else if (e.key === "ArrowLeft") { if (reader.active) window.stepFwd(); }
    else window.jumpChapter(e.key === "ArrowDown" ? 1 : -1);
    return;
  }
  if (e.altKey) return;
  if (e.shiftKey && ["ArrowLeft", "ArrowRight", "ArrowDown"].includes(e.key)) {
    e.preventDefault(); if (reader.active) window.skipSentence(e.key === "ArrowLeft" ? 1 : e.key === "ArrowRight" ? -1 : 0); return;
  }
  if (e.key === "ArrowLeft") { e.preventDefault(); $("next").click(); }
  if (e.key === "ArrowRight") { e.preventDefault(); $("prev").click(); }
  if (e.key === " ") { e.preventDefault(); $("play").click(); }
});
let clipClearTimer = null, clipActive = false;
function clearBrowserClip() {
  if (clipClearTimer) { clearTimeout(clipClearTimer); clipClearTimer = null; }
  if (!clipActive) return;
  clipActive = false;
  if (navigator.clipboard && navigator.clipboard.writeText) {
    navigator.clipboard.writeText("").catch(() => {});
  }
}
$("copy").onclick = async () => {
  const text = S.paras.join("\n\n");
  if (!text) return toast("متنی برای کپی نیست.");
  try {
    await api("/api/clip", { method: "POST", body: text });
    toast("متن صفحه کپی شد. پس از یک دقیقه و نیم از حافظه‌ی کپی پاک می‌شود.");
    return;
  } catch (e) {
    if (isAndroidShell() || !e || e.locked || e.status !== 404) {
      return toast(errorText(e, "کپی نشد؛ متن را انتخاب و کپی کنید."));
    }
  }
  try {
    await navigator.clipboard.writeText(text);
    clipActive = true;
    if (clipClearTimer) clearTimeout(clipClearTimer);
    clipClearTimer = setTimeout(clearBrowserClip, 90000);
    toast("متن صفحه کپی شد. پس از یک دقیقه و نیم از حافظه‌ی کپی پاک می‌شود.");
  } catch (e) {
    toast("کپی نشد؛ متن را انتخاب و کپی کنید.");
  }
};

/* ---------------- reading aloud ----------------
   Speech is made sentence by sentence and played on the Web Audio clock: each sentence is
   scheduled to start exactly when the previous one ends (plus a natural pause), and the next
   sentences and the next page are prepared ahead, so there is no wait between paragraphs. */
const ttsCache = new Map();  // text -> Promise<blob URL> (voice test / dictionary)
async function ttsUrl(text, voiceId = S.settings.voice) {
  const key = voiceId + "|" + S.settings.speed + "|" + text;
  if (!ttsCache.has(key)) {
    const p = api("/api/tts", { method: "POST", headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ text, voice: voiceId, speed: S.settings.speed }) })
      .then(r => r.blob()).then(b => URL.createObjectURL(b));
    p.catch(() => ttsCache.delete(key));
    ttsCache.set(key, p);
    if (ttsCache.size > 40) { const [k, old] = ttsCache.entries().next().value; ttsCache.delete(k); old.then(URL.revokeObjectURL, () => {}); }
  }
  return ttsCache.get(key);
}
const audio = $("audio");
let actx = null;
function ensureAudio() {  // call inside a click/drop so the Mac lets sound start later on its own
  // "playback" asks for a larger sound buffer than the default low-latency one, so a busy moment
  // (speech being made in the background) cannot starve the sound and crackle
  if (!actx) {
    const AC = window.AudioContext || window.webkitAudioContext;
    try { actx = new AC({ latencyHint: "playback" }); } catch (e) { actx = new AC(); }
  }
  if (actx.state === "suspended" && !reader.paused) actx.resume();
  return actx;
}
// the reading's own volume (read-together makes it quieter); words said elsewhere keep theirs
let readGain = null, uiDuck = 1;

/* The buttons said aloud, in the book's own Persian voice (the «گفتن دکمه‌ها» setting, F2): for someone who cannot
   see the screen. macOS and iOS have no Persian voice for VoiceOver, so without this a blind reader hears nothing
   useful. Each control reached with the keyboard is said with what it is and its state; a window opening is named;
   messages are said. It has its own sound, so it is heard while a book is paused; the book is made quieter under it. */
const uiSpeech = { gen: 0, src: null, ctx: null, cache: new Map(), timer: 0, dialog: null };
function uiCtx() {
  if (!uiSpeech.ctx) { const AC = window.AudioContext || window.webkitAudioContext; uiSpeech.ctx = new AC(); }
  if (uiSpeech.ctx.state === "suspended") uiSpeech.ctx.resume();
  return uiSpeech.ctx;
}
function stopUiSpeech() {
  uiSpeech.gen++; clearTimeout(uiSpeech.timer);
  if (uiSpeech.src) { try { uiSpeech.src.stop(); } catch (e) {} uiSpeech.src = null; }
  if (uiDuck !== 1) { uiDuck = 1; if (readGain && actx) readOut(); }
}
function uiSound(text) {
  const speed = Math.min(1.6, (Number(S.settings.speed) || 1) * 1.1);
  const key = S.settings.voice + "|" + speed + "|" + text;
  if (!uiSpeech.cache.has(key)) {
    const p = api("/api/tts", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ text, voice: S.settings.voice, speed, quick: true }) }).then(r => r.arrayBuffer());
    p.catch(() => uiSpeech.cache.delete(key));
    uiSpeech.cache.set(key, p);
    if (uiSpeech.cache.size > 200) uiSpeech.cache.delete(uiSpeech.cache.keys().next().value);
  }
  return uiSpeech.cache.get(key);
}
// (after: a message said once the name being said is done, not instead of it; force: said even with the setting off)
async function sayUi(text, { now = false, after = false, force = false } = {}) {
  if (!force && !(S.settings && S.settings.speakUi)) return;
  text = String(text || "").replace(/[\u2066-\u2069]/g, "").replace(/\s+/g, " ").trim().slice(0, 320);
  if (!text) return;
  if (after && uiSpeech.src) {
    const was = uiSpeech.src;
    await new Promise(r => {
      const done = () => { clearTimeout(t); was.removeEventListener("ended", done); r(); };
      const t = setTimeout(done, 6000);
      was.addEventListener("ended", done, { once: true });
    });
  }
  stopUiSpeech();
  const gen = uiSpeech.gen;
  // a moment's wait: going quickly past several buttons says only the one stopped on
  if (!now) { await new Promise(r => { uiSpeech.timer = setTimeout(r, 110); }); if (gen !== uiSpeech.gen) return; }
  try {
    const bytes = await uiSound(text);
    if (gen !== uiSpeech.gen || bytes.byteLength <= 44) return;
    const ctx = uiCtx(), buf = await ctx.decodeAudioData(bytes.slice(0));
    if (gen !== uiSpeech.gen) return;
    const src = ctx.createBufferSource();
    src.buffer = buf; src.connect(ctx.destination);
    uiSpeech.src = src;
    if (reader.active && !reader.paused && actx) { uiDuck = 0.3; readOut(); }
    src.onended = () => { if (uiSpeech.src === src) { uiSpeech.src = null; uiDuck = 1; if (readGain && actx) readOut(); } };
    src.start();
  } catch (e) {}
}
const uiClean = s => String(s || "").replace(/\s*\((?:Shift|⌘|Ctrl|Esc|F\d)[^)]*\)\s*/g, " ").replace(/\s+/g, " ").trim();
function uiName(el) {
  let n = el.getAttribute("aria-label") || "";
  if (!n && el.getAttribute("aria-labelledby")) n = el.getAttribute("aria-labelledby").split(/\s+/).map(id => ($(id) || {}).textContent || "").join(" ");
  if (!n && el.labels && el.labels.length) { const c = el.labels[0].cloneNode(true); c.querySelectorAll(".hint, input, select").forEach(x => x.remove()); n = c.textContent; }
  if (!n && el.matches("input, textarea")) n = el.placeholder || "";
  if (!n) { const c = el.cloneNode(true); c.querySelectorAll("svg, .hint").forEach(x => x.remove()); n = c.textContent; }
  if (!n) n = el.title || "";
  return uiClean(n);
}
function uiDescribe(el) {
  if (el.matches(".text p[data-i]")) return "بند " + fa(+el.dataset.i + 1) + ": " + el.textContent.trim().split(/\s+/).slice(0, 14).join(" ");
  const name = uiName(el), bits = [name];
  const type = (el.getAttribute("type") || "").toLowerCase();
  if (el.matches("input[type=checkbox], [role=switch], [role=checkbox]")) bits.push((el.checked || el.getAttribute("aria-checked") === "true") ? "روشن" : "خاموش");
  else if (el.matches("input[type=radio]")) bits.push(el.checked ? "انتخاب‌شده" : "انتخاب‌نشده");
  else if (el.tagName === "SELECT") bits.push("فهرست", "اکنون: " + ((el.selectedOptions[0] || {}).textContent || ""));
  else if (type === "range") bits.push("لغزنده", el.getAttribute("aria-valuetext") || fa(el.value));
  else if (el.matches("textarea, input:not([type]), input[type=text], input[type=search], input[type=number]")) bits.push("کادر نوشتن", el.value ? "نوشته: " + el.value.slice(0, 40) : "خالی");
  else if (el.tagName === "SUMMARY") bits.push("منو", el.parentElement && el.parentElement.open ? "باز" : "بسته");
  else if (el.tagName === "A") bits.push("پیوند");
  else if (el.tagName === "BUTTON" || el.getAttribute("role") === "button") { bits.push("دکمه"); if (el.getAttribute("aria-pressed") === "true") bits.push("انتخاب‌شده"); if (el.getAttribute("aria-expanded") === "true") bits.push("باز"); }
  if (el.disabled || el.getAttribute("aria-disabled") === "true") bits.push("غیرفعال");
  return bits.filter(Boolean).join("، ");
}
document.addEventListener("focusin", e => {
  if (!S.settings || !S.settings.speakUi) return;
  const el = e.target;
  if (!el || el === document.body || !el.matches) return;
  if (uiSpeech.quiet === el) { uiSpeech.quiet = null; return; }
  let said = uiDescribe(el);
  const dlg = el.closest("[role=dialog]");
  if (dlg !== uiSpeech.dialog) {
    uiSpeech.dialog = dlg;
    const t = dlg && dlg.getAttribute("aria-labelledby") && $(dlg.getAttribute("aria-labelledby"));
    if (t) said = "پنجره‌ی " + uiClean(t.textContent) + ". " + said;
  }
  if (said) sayUi(said);
  warmUiAround(el);
});
// the controls a Tab or Shift+Tab away are made ahead, one after another, so moving on is said at once
// (a phrase heard for the first time takes about a second to make; one made before, none)
let uiWarmT = 0;
function warmUiAround(el) {
  clearTimeout(uiWarmT);
  uiWarmT = setTimeout(async () => {
    const root = el.closest(".panel:not([hidden])") || document;
    const all = [...root.querySelectorAll("button, select, input, textarea, summary, a[href], [tabindex]")]
      .filter(x => !x.disabled && x.tabIndex >= 0 && x.offsetParent !== null);
    const i = all.indexOf(el);
    if (i < 0) return;
    for (const x of [all[i + 1], all[i - 1], all[i + 2], all[i + 3]]) {
      if (!x || !S.settings.speakUi || document.activeElement !== el) return;
      const t = uiDescribe(x).replace(/\s+/g, " ").trim().slice(0, 320);
      if (t) { try { await uiSound(t); } catch (e) {} }
    }
  }, 600);
}
document.addEventListener("change", e => {
  if (!S.settings || !S.settings.speakUi || !e.target.matches) return;
  const el = e.target;
  if (el.matches("input[type=checkbox]")) sayUi(el.checked ? "روشن" : "خاموش", { now: true });
  else if (el.tagName === "SELECT") sayUi((el.selectedOptions[0] || {}).textContent || "", { now: true });
});
document.addEventListener("input", e => {
  if (S.settings && S.settings.speakUi && e.target.matches && e.target.matches("input[type=range]")) sayUi(e.target.getAttribute("aria-valuetext") || fa(e.target.value));
});
function setSpeakUi(on) {
  if (S.settings && !S.settings.speakUiAsked) setSetting("speakUiAsked", true);
  setSetting("speakUi", !!on);
  if ($("speakUi")) $("speakUi").checked = !!on;
  ensureAudio();
  if (on) sayUi(`گفتن دکمه‌ها روشن شد. با کلید تب میان دکمه‌ها بروید و با کلید فاصله یا اینتر بزنید. ${cmdWord()} و آی می‌گوید کجا هستید. ${cmdWord()} و شیفت و وی گفتن دکمه‌ها را خاموش می‌کند.`, { now: true, force: true });
  else { stopUiSpeech(); sayUi("گفتن دکمه‌ها خاموش شد.", { now: true, force: true }); }
}
/* «گوش دادن» in the settings and the other windows of choices, for someone who cannot see them: each section's name,
   what it says, what can be chosen and what is chosen now, said in the book's voice over the open window (the book
   itself is not touched; a book being read is paused). A second press stops. */
const LISTEN_PANELS = ["settings", "visionPanel", "voicePanel", "togetherPanel", "pairsPanel", "voiceMeterPanel", "aboutPanel", "lockForm", "bioPanel", "wordsPanel"];
const LISTEN_ICON = '<svg class="gl-ic" viewBox="0 0 24 24" aria-hidden="true" focusable="false"><path d="M4 9.5h3.5L12 5.5v13l-4.5-4H4z" fill="currentColor"/><path d="M15.5 9a4 4 0 0 1 0 6" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/></svg>';
function spokenText(el) {
  const c = el.cloneNode(true);
  c.querySelectorAll("svg, input, select, textarea, .listen-set, [hidden], [aria-hidden=true]").forEach(x => x.remove());
  c.querySelectorAll("*").forEach(x => x.after(" "));  // (a name and its tag, side by side, are two words)
  return uiClean(c.textContent.replace(/«\s*▶\s*»/g, "«پخش»").replace(/\s*\([؟?]+\)/g, "، با علامت سؤال").replace(/[▶●■↺−+]/g, " ")).replace(/\s+([،؛:.!؟»])/g, "$1");
}
function spokenParts(root) {
  const out = [];
  const add = t => { t = String(t || "").replace(/\s+/g, " ").trim(); if (/[\p{L}\p{N}]/u.test(t)) out.push(/[.!?؟:؛…]$/.test(t) ? t : t + "."); };
  const shown = el => !el.hidden && getComputedStyle(el).display !== "none" && getComputedStyle(el).visibility !== "hidden";
  const walk = el => {
    if (el.matches(".listen-set, .guide-listen, .panel-head, .scale, .bio-zoom, svg, script, style, [aria-hidden=true]") || !shown(el)) return;
    if (el.matches("details:not([open])")) { const s = el.querySelector("summary"); if (s) add(`منوی «${spokenText(s)}» بسته است`); return; }
    if (el.matches("label") && el.querySelector("input[type=checkbox]")) {
      const c = el.cloneNode(true), hint = c.querySelector(".hint"), more = hint ? spokenText(hint) : "";
      if (hint) hint.remove();
      add(`${spokenText(c)}: ${el.querySelector("input[type=checkbox]").checked ? "روشن است" : "خاموش است"}`);
      add(more);
      return;
    }
    if (el.matches("[role=radiogroup], [role=group], .hlpick")) {
      // (the choices themselves: a choice's own small buttons, as «▶» on a voice, are left out)
      let items = [...el.querySelectorAll("label, [role=radio]")].filter(shown);
      if (!items.length) items = [...el.querySelectorAll("button")].filter(shown);
      if (items.length) {
        const name = i => uiClean(i.getAttribute("aria-label") || (i.querySelector("input[aria-label]") || { getAttribute: () => "" }).getAttribute("aria-label") || spokenText(i));
        add("گزینه‌ها: " + items.map(name).filter(Boolean).join("، "));
        const chosen = items.filter(i => i.querySelector("input:checked") || i.matches("[aria-checked=true], [aria-pressed=true], .on"));
        if (chosen.length) add("اکنون: " + chosen.map(name).join("، "));
        return;
      }
    }
    if (el.matches("select")) return add("اکنون: " + ((el.selectedOptions[0] || {}).textContent || ""));
    if (el.matches("input[type=password]")) return add("کادر رمز");
    if (el.matches("input[type=range], input[type=file], input[type=checkbox], input[type=radio]")) return;  // said by their label
    if (el.matches("input, textarea")) return add("کادر نوشتن: " + (el.getAttribute("aria-label") || el.placeholder || ""));
    if (el.matches("button, .btn")) { const n = uiClean(el.getAttribute("aria-label") || spokenText(el)); return n && add("دکمه‌ی " + n); }
    if (el.matches("p, h2, h3, h4, li, summary, label, span, output, .lbl, .hint, .say") && !el.querySelector("button, input, select, textarea, details")) return add(spokenText(el));
    for (const n of el.childNodes) { if (n.nodeType === 3) add(uiClean(n.textContent)); else if (n.nodeType === 1) walk(n); }
  };
  for (const r of root) walk(r);
  return out;
}
// (pieces short enough for one take of the voice: cut at the ends of sentences, a very long one at its commas)
function spokenPieces(parts, max = 220) {
  const out = [];
  let cur = "";
  for (const part of parts) for (const sentence of part.match(/\S.*?(?:[.!?؟]+(?=\s|$)|$)/gs) || [part]) {   // (a dot inside a number or an address ends nothing)
    for (const s of sentence.length > max ? sentence.match(/[^،؛,]+[،؛,]?/g) || [sentence] : [sentence]) {
      if (cur && cur.length + s.length > max) { out.push(cur.trim()); cur = ""; }
      cur += s + " ";
    }
  }
  if (cur.trim()) out.push(cur.trim());
  return out;
}
let listeningButton = null;
function markListening(button) {
  if (listeningButton) { listeningButton.classList.remove("on"); listeningButton.setAttribute("aria-pressed", "false"); }
  listeningButton = button;
  if (button) { button.classList.add("on"); button.setAttribute("aria-pressed", "true"); }
}
async function listenTo(button, roots) {
  if (listeningButton === button) { stopUiSpeech(); markListening(null); return; }
  const pieces = spokenPieces(spokenParts(roots));
  if (!pieces.length) return;
  if (reader.active && !reader.paused) $("play").click();  // one voice at a time
  stopUiSpeech();
  markListening(button);
  const gen = uiSpeech.gen;
  try {
    const ctx = uiCtx();
    for (let i = 0; i < pieces.length && gen === uiSpeech.gen; i++) {
      const bytes = await uiSound(pieces[i]);
      if (i + 1 < pieces.length) uiSound(pieces[i + 1]).catch(() => {});  // made while this one is heard
      if (gen !== uiSpeech.gen) break;
      if (bytes.byteLength <= 44) continue;
      const buf = await ctx.decodeAudioData(bytes.slice(0));
      if (gen !== uiSpeech.gen) break;
      await new Promise(done => {
        const src = ctx.createBufferSource();
        src.buffer = buf; src.connect(ctx.destination);
        uiSpeech.src = src;
        src.onended = () => { if (uiSpeech.src === src) uiSpeech.src = null; done(); };
        src.start();
      });
    }
  } catch (e) { toast(errorText(e, "خواندن شروع نشد.")); }
  if (listeningButton === button) markListening(null);
}
function listenButton(label, roots) {
  const b = document.createElement("button");
  b.type = "button"; b.className = "listen-set";
  b.setAttribute("aria-pressed", "false"); b.setAttribute("aria-label", label);
  b.innerHTML = LISTEN_ICON + "<span>گوش دادن</span>";
  b.onclick = e => { e.preventDefault(); listenTo(b, roots()); };
  return b;
}
// (made when a window opens: some of its parts are added after the app starts, as on Android)
function addListenButtons(panel) {
  if (!panel || !LISTEN_PANELS.includes(panel.id)) return;
  const body = panel.querySelector(".panel-body"), head = body && body.querySelector(".panel-head");
  if (!head) return;
  if (!head.querySelector(".listen-set")) head.insertBefore(listenButton("گوش دادن به همه‌ی این صفحه", () => [...body.children].filter(x => x !== head)), head.querySelector("[data-close]"));
  if (panel.id !== "settings" && panel.id !== "visionPanel") return;
  for (const field of body.querySelectorAll(":scope > .field, :scope > section")) {
    if (field.querySelector(":scope > .listen-set")) continue;
    const title = field.querySelector("h3, .lbl, label, summary");
    const name = title ? spokenText(title).replace(/[:：].*$/, "").slice(0, 40) : "";
    field.prepend(listenButton(name ? `گوش دادن به «${name}»` : "گوش دادن به این بخش", () => [field]));
  }
}

// sound may start only from a key press or a click: the first one after the app opens wakes the spoken buttons' sound
for (const type of ["keydown", "pointerdown"]) addEventListener(type, () => { if (S.settings && S.settings.speakUi) uiCtx(); }, true);
// Keys that work anywhere, even with a window open: ⌘⇧V (Ctrl+Shift+V) or F2 turn the spoken buttons on or off,
// ⌘I (Ctrl+I) says where you are, ⌘⇧F (Ctrl+Shift+F) searches the whole book. (On a Mac keyboard F2 alone changes the
// screen's brightness: only fn+F2 is F2, so the letter keys and the menu bar's «دسترس‌پذیری» come first.)
addEventListener("keydown", e => {
  if (document.body.classList.contains("locked")) return;
  const cmd = e.metaKey || e.ctrlKey;
  let what = "";
  if (e.key === "F2" && !cmd && !e.altKey) what = "speak-ui";
  else if (cmd && e.shiftKey && !e.altKey && e.code === "KeyV" && !e.target.closest?.("input, textarea, [contenteditable]")) what = "speak-ui";
  else if (cmd && !e.shiftKey && !e.altKey && e.code === "KeyI" && !e.target.closest?.("input, textarea, [contenteditable]")) what = "where";
  else if (cmd && e.shiftKey && !e.altKey && e.code === "KeyF" && S.doc) what = "book-search";
  else if (cmd && !e.altKey && e.code === "KeyD" && S.doc) what = e.shiftKey ? "marks" : "mark-here";
  else if (cmd && !e.shiftKey && !e.altKey && e.code === "KeyL" && S.doc && !e.target.closest?.("input, textarea, [contenteditable]")) what = "contents";
  else if (cmd && !e.shiftKey && !e.altKey && e.code === "KeyG" && S.doc) what = "go-page";
  if (!what) return;
  e.preventDefault(); e.stopPropagation();
  window.khanaMenu(what);
}, true);

// Said when Ketab Khan opens, the first three times, until it is answered: someone who cannot see the screen cannot
// read the hint on it. Enter (the easiest key to find) within half a minute turns the spoken buttons on.
let speakOffer = null;
function offerSpokenButtons() {
  const s = S.settings || {};
  if (s.speakUi) { setTimeout(() => sayUi("کتاب‌خوان باز شد. گفتن دکمه‌ها روشن است. با کلید تب میان دکمه‌ها بروید.", { force: true, now: true }), 1300); return; }
  if (s.speakUiAsked || (Number(s.speakUiOffers) || 0) >= 3) return;
  setSetting("speakUiOffers", (Number(s.speakUiOffers) || 0) + 1);
  speakOffer = { until: Date.now() + 30000 };
  setTimeout(() => { if (speakOffer) sayUi("کتاب‌خوان باز شد. اگر صفحه را نمی‌بینید، کلید اینتر را بزنید تا کتاب‌خوان نام دکمه‌ها را برایتان بگوید.", { force: true, now: true }); }, 1300);
  const off = () => { speakOffer = null; removeEventListener("keydown", onKey, true); removeEventListener("pointerdown", off, true); };
  const onKey = e => {
    if (!speakOffer || Date.now() > speakOffer.until) return off();
    const idle = !document.activeElement || document.activeElement === document.body || document.activeElement === document.documentElement;
    if (e.key === "Enter" && idle) { e.preventDefault(); e.stopPropagation(); off(); setSetting("speakUiAsked", true); setSpeakUi(true); }
    else if (e.key !== "Tab" && e.key !== "Shift") off();
  };
  addEventListener("keydown", onKey, true);
  addEventListener("pointerdown", off, true);
}

// «کجا هستم؟» (⌘I): the book, the page, the chapter, reading or not, and the time left, said in Persian
async function whereAmI() {
  if (!S.doc) return sayUi("صفحه‌ی آغاز کتاب‌خوان. کتابی باز نیست. برای باز کردن کتاب‌های داستان، با کلید تب به دکمه‌ی طاقچه بروید.", { force: true, now: true });
  const bits = [];
  bits.push("کتاب «" + String(S.doc.title || S.doc.name || "").replace(/\.[A-Za-z0-9]{1,6}$/, "") + "»");
  const piece = reader.active ? pieceNow() : null, page = piece ? piece.page : S.page;
  bits.push(`صفحه‌ی ${fa(page)} از ${fa(S.doc.pages)}`);
  try {
    const { list } = await loadChapters();
    const ch = list.filter(c => (c.page | 0) <= page && c.title !== "آغاز کتاب").pop();
    if (ch) bits.push("فصل «" + ch.title + "»");
  } catch (e) {}
  bits.push(reader.active ? (reader.paused ? "خواندن مکث شده" : "در حال خواندن") : "خواندن متوقف است");
  const left = $("bookTime") && !$("bookTime").hidden ? $("bookTime").textContent.replace("·", "، ") : "";
  if (left) bits.push(left);
  sayUi(bits.join("، ") + ".", { force: true, now: true });
}

// A short soft sound when a new page begins to be heard, another when a new chapter does (the setting «turnSounds»).
// Timed on the reading's own clock, with the sentence it goes with, so it is heard as the page begins, not before.
function turnTone(chapter, at = 0, ctx = null) {
  try {
    const c = ctx || uiCtx(), t0 = Math.max(c.currentTime + 0.01, at);
    const notes = chapter ? [392, 523.25, 659.25] : [880, 660];
    const out = c.createGain(); out.gain.value = 0.12; out.connect(c.destination);
    const nodes = [];
    notes.forEach((f, i) => {
      const t = t0 + i * (chapter ? 0.13 : 0.08), o = c.createOscillator(), g = c.createGain();
      o.type = "sine"; o.frequency.value = f;
      g.gain.setValueAtTime(0.0001, t); g.gain.exponentialRampToValueAtTime(1, t + 0.015); g.gain.exponentialRampToValueAtTime(0.0001, t + (chapter ? 0.45 : 0.22));
      o.connect(g); g.connect(out); o.start(t); o.stop(t + 0.5); nodes.push(o);
    });
    return nodes;
  } catch (e) { return []; }
}
let toneAt = { doc: null, page: 0 };
function turnSoundFor(piece) {
  if (!S.settings.turnSounds || !actx || piece.p < 0) return;
  if (toneAt.doc === S.doc && toneAt.page === piece.page) return;
  const first = toneAt.doc !== S.doc;
  toneAt = { doc: S.doc, page: piece.page };
  // (the page reading starts on is not a turn; the chapters are looked up then, so a chapter's sound is known later)
  if (first) { if (bookChapters.doc !== S.doc.id) loadChapters().catch(() => {}); return; }
  const chapter = bookChapters.doc === S.doc.id && bookChapters.list.some(c => (c.page | 0) === piece.page && c.title !== "آغاز کتاب");
  const nodes = turnTone(chapter, piece.t0 - (chapter ? 0.5 : 0.25), actx);
  nodes.forEach(n => { reader.sources.push(n); n.onended = () => { const k = reader.sources.indexOf(n); if (k >= 0) reader.sources.splice(k, 1); }; });
}

// Search the whole book: page after page, the matches listed (and said), one picked is read from there
const bookSearch = { run: 0 };
const normFa = s => String(s || "").replace(/[\u064B-\u065F\u0670\u0640]/g, "").replace(/\u200c/g, " ").replace(/[يى]/g, "ی").replace(/ك/g, "ک").replace(/[أإٱ]/g, "ا").replace(/ۀ/g, "ه").replace(/\s+/g, " ").toLowerCase();
function openBookSearch() {
  if (!S.doc) return toast("اول یک کتاب را باز کنید.");
  openPanel("bookSearchPanel");
  if ($("q").value.trim() && !$("bsQ").value) $("bsQ").value = $("q").value.trim();
  $("bsQ").focus(); $("bsQ").select();
}
async function runBookSearch() {
  const q = normFa($("bsQ").value).trim();
  if (q.length < 2) return toast("دست‌کم دو حرف بنویسید.");
  const run = ++bookSearch.run, doc = S.doc, list = $("bsList"), status = $("bsStatus");
  list.replaceChildren();
  $("bsStop").hidden = false; $("bsGo").disabled = true;
  let found = 0;
  const say = m => { status.textContent = m; };
  try {
    for (let n = 1; n <= doc.pages && found < 300; n++) {
      if (bookSearch.run !== run || S.doc !== doc) return;
      if (n === 1 || n % 5 === 0) say(`در حال گشتن صفحه‌ی ${fa(n)} از ${fa(doc.pages)}… (${fa(found)} پیدا شد)`);
      let paras;
      try { paras = await getParas(n); } catch (e) { continue; }
      (paras || []).forEach((t, p) => {
        const norm = normFa(t);
        let at = norm.indexOf(q);
        while (at >= 0 && found < 300) {
          found++;
          // (a short piece around the match; its place in the original is near enough for «read from here»)
          const words = String(t).split(/\s+/), before = normFa(norm.slice(0, at)).split(" ").length - 1;
          const snip = words.slice(Math.max(0, before - 5), before + 8).join(" ");
          const li = document.createElement("li"), b = document.createElement("button");
          b.type = "button"; b.className = "bs-hit";
          b.textContent = `صفحه‌ی ${fa(n)}: …${snip}…`;
          const off = Math.max(0, Math.round(at / Math.max(1, norm.length) * String(t).length) - 1);
          b.onclick = async () => { $("bookSearchPanel").hidden = true; await loadPage(n); const start = spokenSentences(S.paras[p] || "").filter(s => s.start <= off).pop(); readFrom(p, start ? start.start : 0, { reason: "خواندن از جای پیداشده…" }); };
          li.append(b); list.append(li);
          at = norm.indexOf(q, at + q.length);
        }
      });
    }
    const msg = found ? `${fa(found)} جا پیدا شد${found >= 300 ? " (فقط ۳۰۰ تای اول)" : ""}. با کلید تب میان نتیجه‌ها بروید و برای خواندن از آنجا اینتر را بزنید.` : "چیزی پیدا نشد.";
    say(msg); announce(msg);
    if (found) setTimeout(() => list.querySelector("button")?.focus(), 2600);
  } finally { if (bookSearch.run === run) { $("bsStop").hidden = true; $("bsGo").disabled = false; } }
}
$("bookSearchBtn").onclick = openBookSearch;
// the book's chapters, said, and going to a page (⌘L the list, ⌘G the page number first)
const faDigits = t => String(t).replace(/[۰-۹]/g, d => "۰۱۲۳۴۵۶۷۸۹".indexOf(d)).replace(/[٠-٩]/g, d => "٠١٢٣٤٥٦٧٨٩".indexOf(d));
async function openToc(pageFirst) {
  if (!S.doc) return toast("اول یک کتاب را باز کنید.");
  const doc = S.doc, list = $("tocList"), status = $("tocStatus");
  openPanel("tocPanel");
  $("tocPage").value = ""; $("tocPage").placeholder = `۱ تا ${fa(doc.pages)}`;
  list.replaceChildren();
  status.textContent = "در جست‌وجوی فصل‌های کتاب…";
  if (pageFirst) $("tocPage").focus();
  const { list: found } = await loadChapters();
  if (S.doc !== doc || $("tocPanel").hidden) return;
  const piece = reader.active ? pieceNow() : null, here = piece ? piece.page : S.page;
  const chapters = found.filter(c => (c.page | 0) >= 1 && (c.page | 0) <= doc.pages).sort((a, b) => a.page - b.page);
  const cur = chapters.filter(c => c.page <= here).pop();
  let curBtn = null;
  for (const c of chapters) {
    const li = document.createElement("li"), b = document.createElement("button");
    b.type = "button"; b.className = "bs-hit";
    b.textContent = `${c.title || "فصل"} — صفحه‌ی ${fa(c.page)}`;
    if (c === cur) { b.setAttribute("aria-current", "true"); curBtn = b; }
    b.onclick = () => goTocPage(c.page, c.title);
    li.append(b); list.append(li);
  }
  const where = `شما در صفحه‌ی ${fa(here)} از ${fa(doc.pages)} هستید${cur && cur.title ? "، فصل «" + cur.title + "»" : ""}.`;
  const msg = pageFirst
    ? `${where} شماره‌ی صفحه را بنویسید و اینتر را بزنید.`
    : chapters.length >= 2
      ? `این کتاب ${fa(chapters.length)} فصل دارد. ${where} با فلش‌ها میان فصل‌ها بروید و برای خواندن اینتر را بزنید. یا شماره‌ی صفحه را بنویسید.`
      : `فهرست فصل‌های این کتاب پیدا نشد. ${where} شماره‌ی صفحه را بنویسید و اینتر را بزنید.`;
  status.textContent = msg;
  announce(msg);
  if (!pageFirst) { const to = chapters.length >= 2 ? (curBtn || list.querySelector("button")) : $("tocPage"); uiSpeech.quiet = to; to.focus(); }
}
async function goTocPage(page, title = "") {
  if (!S.doc) return;
  page = Math.min(Math.max(1, page | 0), S.doc.pages);
  $("tocPanel").hidden = true;
  announce(title ? `فصل «${title}»، صفحه‌ی ${fa(page)}` : `صفحه‌ی ${fa(page)}`);
  if (reader.active || (S.settings && S.settings.speakUi)) return readAt(page, 0, 0, "رفتن به صفحه…");
  await loadPage(page);
}
function tocGoTyped() {
  const n = parseInt(faDigits($("tocPage").value).replace(/[^0-9]/g, ""), 10);
  if (!S.doc || !n || n < 1 || n > S.doc.pages) { const m = `شماره‌ی صفحه باید از ۱ تا ${fa(S.doc ? S.doc.pages : 1)} باشد.`; $("tocStatus").textContent = m; return toast(m); }
  goTocPage(n);
}
$("tocBtn").onclick = () => openToc(false);
$("tocGo").onclick = tocGoTyped;
$("tocPage").addEventListener("keydown", e => { if (e.key === "Enter") { e.preventDefault(); tocGoTyped(); } });
// arrows up and down move between the chapters, the bookmarks and the search results, as in a list
for (const id of ["tocList", "marksList", "bsList"]) $(id).addEventListener("keydown", e => {
  if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
  const items = [...$(id).querySelectorAll("button.bs-hit, button.mark-go")];
  const k = items.indexOf(document.activeElement);
  if (k < 0) return;
  e.preventDefault();
  const to = items[Math.min(items.length - 1, Math.max(0, k + (e.key === "ArrowDown" ? 1 : -1)))];
  if (to) to.focus();
});
$("bsGo").onclick = runBookSearch;
$("bsQ").addEventListener("keydown", e => { if (e.key === "Enter") { e.preventDefault(); runBookSearch(); } });
$("bsStop").onclick = () => { bookSearch.run++; $("bsStop").hidden = true; $("bsGo").disabled = false; $("bsStatus").textContent = "جست‌وجو متوقف شد."; };

// The Mac app's «Now Playing»: what is read and whether it plays, so the Mac's play key, headphones and Control Center
// can pause and go on (the Mac app sends them back as menu commands). Elsewhere the request is simply not answered.
let nowPlayingSent = "";
function tellNowPlaying() {
  if (!window.KHANA_PDF_VIEW) return;
  const state = !reader.active ? "stopped" : reader.paused ? "paused" : "playing";
  const title = S.doc ? String(S.doc.title || S.doc.name || "").replace(/\.[A-Za-z0-9]{1,6}$/, "").slice(0, 120) : "";
  const key = state + "|" + title;
  if (key === nowPlayingSent) return;
  nowPlayingSent = key;
  jpost("/api/now_playing", { state, title }).catch(() => {});
}
function readOut() {
  if (!readGain || readGain.context !== actx) { readGain = actx.createGain(); readGain.connect(actx.destination); }
  readGain.gain.value = guideVolume() * sleepTimer.fade * uiDuck;
  return readGain;
}
const bufCache = new Map();  // voice|speed|text -> Promise<AudioBuffer>
// Android can prepare several sentences faster than real time when the requests overlap.
// Start them in reading order and bound the work; playback still awaits each piece in order.
const speechConcurrency = /Android/.test(navigator.userAgent) ? Math.max(1, Math.min(3, Math.floor((navigator.hardwareConcurrency || 2) / 2))) : 1;
const speechTasks = [];
let speechRunning = 0;
// (urgent: the sentences after a change of voice or speed go before everything already waiting)
function queueSpeech(make, urgent, key) {
  return new Promise((resolve, reject) => {
    speechTasks[urgent ? "unshift" : "push"]({ make, resolve, reject, key });
    pumpSpeech();
  });
}
// What makes a reading sentence sound different: a change of any of these makes every sentence prepared before useless.
const speechPrefix = () => lexGen + "|" + S.settings.voice + "|" + S.settings.speed + "|" + (S.settings.naturalTone !== false) + "|" + (S.settings.skipNoise !== false) + "|" + (!!S.settings.poetryMode) + "|" + (S.settings.commaPause || "short") + "|" + (castOn() ? "cast|" : "");
// A new voice or speed: sentences still waiting in the old one are dropped here, and the phone stops making the ones it has begun
// (each was a few seconds of work; a reading keeps up to 30 seconds ahead, so the new voice used to wait about half a minute).
// (counted from the clock, so a page opened again never sends a count lower than one the phone has seen)
let speechGen = Date.now(), speechGenPrefix = "";
const isDropped = e => /^(skipped|cancelled)$/.test(String(e && e.message));
function dropOldSpeech() {
  const now = speechPrefix();
  if (!speechGenPrefix) { speechGenPrefix = now; return; }
  if (now === speechGenPrefix) return;
  speechGenPrefix = now; speechGen = Math.max(speechGen + 1, Date.now());
  for (let k = speechTasks.length - 1; k >= 0; k--) {
    const t = speechTasks[k];
    if (t.key && !t.key.startsWith(now)) { speechTasks.splice(k, 1); bufCache.delete(t.key); t.reject(new Error("skipped")); }
  }
  jpost("/api/tts_gen", { gen: speechGen }).catch(() => {});
}
function pumpSpeech() {
  while (speechRunning < speechConcurrency && speechTasks.length) {
    const task = speechTasks.shift();
    speechRunning++;
    Promise.resolve().then(task.make).then(task.resolve, task.reject).finally(() => {
      speechRunning--;
      pumpSpeech();
    });
  }
}
// (near: the piece's «before» and «after», which tell the voice whether «می‌برد» is now or then)
function speechBuffer(text, run, urgent, near = {}) {
  if (!speechGenPrefix) speechGenPrefix = speechPrefix();
  const voice = near.voice || S.settings.voice;
  const key = speechPrefix() + (near.voice ? near.voice + "|" : "") + text + "|" + (near.before || "").slice(-200);
  if (!bufCache.has(key)) {
    // (gen: the phone drops this sentence when the voice or speed changes while it is being made)
    const body = JSON.stringify({ text, voice, speed: S.settings.speed, gen: speechGen, before: near.before || "", after: near.after || "" });
    // a piece queued for reading that was stopped or jumped away from is skipped, so the new
    // position does not wait behind sentences nobody will hear
    const owner = { run };
    const p = queueSpeech(() => {
      if (owner.run !== undefined && reader.run !== owner.run && !owner.keep) throw new Error("skipped");
      return api("/api/tts", { method: "POST", headers: { "Content-Type": "application/json" }, body });
    }, urgent, key)
      // (a text with nothing to say comes back as a sound with no samples, which WebKit refuses with
      // «Decoding failed»: a moment's silence, and the reading goes on)
      .then(r => r.arrayBuffer()).then(b => b.byteLength <= 44 ? ensureAudio().createBuffer(1, 1, 22050) : ensureAudio().decodeAudioData(b));
    p.owner = owner;
    p.catch(() => bufCache.delete(key));
    bufCache.set(key, p);
    if (bufCache.size > 80) bufCache.delete(bufCache.keys().next().value);
  }
  const p = bufCache.get(key);
  if (p.owner && p.owner.run !== undefined) p.owner.run = run;  // still wanted by the new reading position
  return p;
}

// A page's paragraphs -> speakable pieces: sentences, and long sentences cut at commas.
// (fromOff: in paragraph fromPara, start at the sentence holding this offset)
// How long to wait before a piece, by what it and the one before do: a title has room around it, a new
// paragraph is a new thought, a question is left to sink in, and more is coming after a comma.
function isTitleLine(p) {
  const t = p.trim();
  return t.length <= 70 && t.split(/\s+/).length <= 10 && /[\p{L}\p{N}»”)\]]$/u.test(t);
}
function spokenSentences(text) {
  const out = [];
  let start = 0;
  for (let i = 0; i < text.length; i++) {
    if (!/[.!?؟…]/.test(text[i])) continue;
    if (text[i] === ".") {
      if (/\p{N}/u.test(text[i - 1] || "") && /\p{N}/u.test(text[i + 1] || "")) continue;
      if (/[a-z]/i.test(text[i - 1] || "") && /[a-z]/i.test(text[i + 1] || "")) continue;
      const head = text.slice(start, i + 1);
      // (one letter and its full stop is an initial, not the end of a sentence: «ص. بهرنگی», «م. آزاد»)
      if (/(?:^|[\s«(])(?:[ابپتثجچحخدذرزژسشصضطظعغفقکگلمنهی]|هـ)\.$/.test(head) || /^\s*[\p{N}]{1,2}\.$/u.test(head)) continue;
      if (/(?:^|\s)(?:Mr|Mrs|Ms|Dr|Prof|Sr|Jr|St|vs|e\.g|i\.e)\.$/i.test(head) || /(?:^|\s)(?:[A-Z]\.)+$/.test(head)) continue;
    }
    let end = i + 1;
    while (end < text.length && /[.!?؟…"'’”»)\]]/.test(text[end])) end++;
    while (end < text.length && /\s/.test(text[end])) end++;
    out.push({ start, text: text.slice(start, end) });
    start = end; i = end - 1;
  }
  if (start < text.length) out.push({ start, text: text.slice(start) });
  return out;
}
// A long piece with no comma or full stop (a list of names between « / ») went to the engine whole, which then cut it inside.
// Cut it here instead, after a « / », into runs of about 70 letters or more; every cut is a real slice of the text, so highlighting is unchanged.
function cutAtSlashes(part) {
  if (part.length <= 180) return [part];
  const out = [], re = /\/\s+/g;
  let s = 0, m;
  while ((m = re.exec(part))) {
    const e = m.index + m[0].length;
    if (e - s >= 70 && part.length - e >= 25) { out.push(part.slice(s, e)); s = e; }
  }
  if (s < part.length) out.push(part.slice(s));
  return out.length ? out : [part];
}
// The sentence reading starts with, in phrases: only the first of them has to be made before the sound begins (about one second
// instead of three for a long sentence), and the others are made while it is said. Real slices of the text, cut at its own commas.
function firstPhrases(sent) {
  const out = [], re = /[،؛,;:]\s+/g;
  let s = 0, m;
  while ((m = re.exec(sent))) {
    const e = m.index + m[0].length;
    if (e - s >= 30 && sent.length - e >= 20) { out.push(sent.slice(s, e)); s = e; }
  }
  out.push(sent.slice(s));
  return out;
}
// (not where more is made ready before the sound begins, as the listener asked)
const soundSoon = readAhead => S.settings.smoothBuffer !== "extra" && (S.settings.readAhead !== "page" || readAhead === "now");
// The story around a piece: the three paragraphs before it and the one after
function nearText(paras, i, start, end) {
  return { before: [...paras.slice(Math.max(0, i - 3), i), paras[i].slice(0, start)].join("\n").slice(-7000),
    after: [paras[i].slice(end), ...paras.slice(i + 1, i + 2)].join("\n").slice(0, 1500) };
}
/* ---------------- the characters of a story, each with a voice of their own ----------------
   The core finds who speaks (src/speakers.rs); what is not clear stays with the reading voice, the narrator. */
function castOn() { return !!(S.settings.castVoices && S.doc && !S.doc.isFinglish && (S.voices || []).length > 1); }
const castLines = new WeakMap();  // a page's paragraphs -> { voice: the narrator's, lines: for each paragraph [[from, to, voice], …] }
async function findCast(page, paras) {
  if (!castOn() || !paras || !paras.length) return;
  const s = S.settings, voice = s.voice, known = castLines.get(paras);
  if (known && known.voice === voice) return;
  try {
    const r = await jpost(`/api/speakers?doc=${S.doc.id}&n=${page}&rev=${!!s.reversed}&yeh=${!!s.persianYeh}&tr=${translating()}`, { paras, voice });
    const lines = paras.map(() => []);
    for (const [p, from, to, v] of r.spans) lines[p].push([from, to, v]);
    castLines.set(paras, { voice, lines });
  } catch (e) { }  // (the narrator reads it all)
}
// A stretch of a paragraph (from, to) cut where the speaker changes: [from, to, voice ("": the narrator's), whether it was cut there]
function castCuts(lines, from, to) {
  const out = [];
  let at = from;
  for (const [a, b, v] of lines || []) {
    if (b <= at || a >= to) continue;
    if (a > at) { out.push([at, a, "", at > from]); at = a; }
    const end = Math.min(b, to);
    out.push([at, end, v, at > from]); at = end;
  }
  if (at < to) out.push([at, to, "", at > from]);
  return out;
}
function syncCastUI() {
  const s = S.settings, box = $("castVoices"), hint = $("castHint");
  if (box) box.checked = !!s.castVoices;
  if ($("castExport")) $("castExport").checked = !!s.exportCastVoices;
  if (!hint) return;
  const men = (S.voices || []).filter(v => v.gender === "مرد"), narrator = (S.voices || []).find(v => v.id === s.voice);
  const onlyMan = narrator && men.length === 1 && men[0].id === narrator.id;
  hint.hidden = !s.castVoices || !onlyMan;
  hint.textContent = onlyMan ? `تنها صدای مردانه «${narrator.name}» است و حالا راوی است؛ برای همین مردهای داستان هم صدای زنانه دارند. اگر راوی صدای دیگری باشد، «${narrator.name}» به مردهای داستان می‌رسد.` : "";
}
function piecesFor(page, paras, fromPara, fromOff = 0, soon = false) {
  const out = [];
  const cast = castOn() && castLines.get(paras), lines = cast && cast.voice === S.settings.voice ? cast.lines : null;
  let afterTitle = false;
  paras.forEach((p, i) => {
    if (i < fromPara) return;
    const title = isTitleLine(p);
    let first = true, prevVoice = null;
    for (const sentence of spokenSentences(p)) {
      const start = sentence.start, sent = sentence.text;
      let parts = sent.length > 180 ? sent.split(/(?<=[،؛,:;—–])\s+/).flatMap(cutAtSlashes) : [sent];
      if (soon && !out.length && sent.length > 70) {
        const phrases = firstPhrases(sent);
        if (phrases.every(x => x.length <= 180)) parts = phrases;
      }
      let off = start;
      parts.forEach((part, k) => {
        const begin = p.indexOf(part, off);
        for (const [at, end, voice, turn] of castCuts(lines && lines[i], begin, begin + part.length)) {
          const text = p.slice(at, end);
          if (!/[\p{L}\p{N}]/u.test(text) || i === fromPara && end <= fromOff) continue;
          const before = out.length ? out[out.length - 1].text : "";
          const asked = /[؟?!][»”"'’)\]]*$/.test(before);
          const trailed = /(?:\.\.\.|…)[»”"'’)\]]*$/.test(before);
          const switched = turn || (prevVoice !== null && voice !== prevVoice);
          const pause = title ? 0.58 : afterTitle ? 0.48 : first ? 0.52 : switched ? 0.3 : k > 0 ? 0.14 : trailed ? 0.42 : asked ? 0.38 : 0.26;
          const near = nearText(paras, i, at, end);
          if (voice) near.voice = voice;
          out.push({ page, p: i, start: at, end, sentence: start, text: text.trim(), near, pause: Math.max(0.05, pause * (({ none: 0, short: 0.45, long: 1.45, xlong: 2.6 })[S.settings.sentencePause] ?? 1)) });
          afterTitle = title; first = false; prevVoice = voice;
        }
        first = false; off = begin + part.length;
      });
    }
  });
  return repeatedPieces(out);
}

const reader = { active: false, paused: false, run: 0, queue: [], next: 0, playing: [], lastEnd: 0, lastPage: 0, sources: [], pendingTarget: null };
// what was heard, in the order of the text (see noteHeard)
const heard = [];
const textOrder = (a, b) => (a.page - b.page) || (a.p - b.p) || (a.start - b.start);
let readingWaitText = "";
let readingPauseReason = "";
window.setPauseReason = function (reason) {
  readingPauseReason = reason ? String(reason) : "";
  const el = $("readingState");
  if (el && reader.paused) {
    el.textContent = readingPauseReason || "خواندن مکث شده";
  }
};
window.clearPendingStart = function () {
  reader.pendingTarget = null;
  document.querySelectorAll(".text .w.pending-start").forEach(el => {
    el.classList.remove("pending-start", "pending-pulse");
    el.removeAttribute("aria-current");
  });
  document.querySelectorAll(".text p.pending-read").forEach(el => el.classList.remove("pending-read"));
};
window.markPendingStart = function (paraIdx, offset, wordEl, reason) {
  window.clearPendingStart();
  const p = document.querySelector(`.text p[data-i="${paraIdx}"]`);
  const w = (wordEl && wordEl.isConnected) ? wordEl
    : (p ? ([...p.querySelectorAll(".w")].find(el => +el.dataset.s >= offset) || p.querySelector(".w")) : null);
  if (p) p.classList.add("pending-read");
  if (w) {
    w.classList.add("pending-start");
    w.setAttribute("aria-current", "location");
  }
  reader.pendingTarget = { page: S.page, para: paraIdx, start: offset, started: false, at: Date.now() };
  if (window.setReadingWait) window.setReadingWait(reason || "در حال شروع خواندن از کلمه‌ی انتخاب‌شده…");
};
let prepStartAt = 0, prepTick = null;
function updatePrepBanner(reason, progress = -1, sub = "", forceShow = false) {
  const banner = $("prepBanner");
  if (!banner) return;
  const allow = !S.settings || S.settings.showWaitReason !== false;
  const visible = allow && !!reason && (forceShow || (reader.active && !reader.paused) || !!reader.pendingTarget);
  if (!visible) {
    banner.hidden = true;
    prepStartAt = 0;
    clearInterval(prepTick); prepTick = null;
    return;
  }
  if (!prepStartAt) {
    prepStartAt = Date.now();
    clearInterval(prepTick);
    prepTick = setInterval(() => {
      const t = $("prepTimer");
      if (!t || banner.hidden || !prepStartAt) return;
      const secs = Math.max(1, Math.floor((Date.now() - prepStartAt) / 1000));
      t.textContent = fa(secs) + " ثانیه";
    }, 1000);
  }
  banner.hidden = false;
  if ($("prepTitle") && $("prepTitle").textContent !== reason) $("prepTitle").textContent = reason;
  const fill = $("prepFill");
  if (fill) {
    const det = typeof progress === "number" && progress >= 0 && progress <= 100;
    fill.classList.toggle("indet", !det);
    fill.style.width = det ? Math.max(4, Math.round(progress)) + "%" : "38%";
  }
  const subEl = $("prepSub");
  if (subEl) {
    subEl.textContent = sub || (typeof progress === "number" && progress >= 0
      ? fa(Math.round(progress)) + "٪ آماده شد — خواندن به‌محض آماده شدن شروع می‌شود."
      : "همه‌چیز آفلاین روی دستگاه انجام می‌شود؛ به‌محض آماده شدن، خواندن شروع می‌شود.");
  }
  const secs = Math.floor((Date.now() - prepStartAt) / 1000);
  if ($("prepTimer")) $("prepTimer").textContent = secs >= 1 ? fa(secs) + " ثانیه" : "";
}
window.setReadingWait = function (reason, progress = -1, sub = "") {
  const show = !S.settings || S.settings.showWaitReason !== false;
  readingWaitText = show && reason ? String(reason) : "";
  const el = $("readingState");
  const waiting = !!readingWaitText && ((reader.active && !reader.paused) || !!reader.pendingTarget);
  document.body.classList.toggle("is-waiting", waiting);
  if (el) {
    el.setAttribute("aria-busy", String(waiting));
    const state = waiting ? readingWaitText : (reader.paused ? (readingPauseReason || "خواندن مکث شده") : reader.active ? "در حال خواندن" : "آماده‌ی خواندن");
    if (el.textContent !== state) el.textContent = state;
  }
  updatePrepBanner(waiting ? readingWaitText : "", progress, sub, false);
  if (window.syncTypeControls && $("typePanel") && !$("typePanel").hidden) {
    window.syncTypeControls(waiting ? readingWaitText : (reader.active ? (reader.paused ? "خواندن مکث شد." : "در حال خواندن متن شما…") : ""));
  }
};
function setPlayButton() {
  const wasReading = document.body.classList.contains("is-reading");
  const wasPaused = document.body.classList.contains("is-paused");
  if (reader.active && !reader.paused && (!wasReading || wasPaused)) { setDockPanel(false, $("dockPanel").contains(document.activeElement) ? $("play") : null); $("moreTools").open = false; if ($("bookTools")) $("bookTools").open = false; }
  document.body.classList.toggle("is-paused", !!reader.active && !!reader.paused);
  document.body.classList.toggle("is-reading", !!reader.active);
  if (!reader.active) {
    if (!reader.pendingTarget) {
      readingWaitText = "";
      if (S.pageDone !== false) updatePrepBanner("", -1, "", false);
    }
  }
  const isPlaying = !!(reader.active && !reader.paused);
  $("play").setAttribute("aria-pressed", String(isPlaying));
  $("play").setAttribute("aria-label", isPlaying ? "مکث خواندن" : reader.paused ? "ادامه‌ی خواندن" : "شروع خواندن");
  const playIc = $("play").querySelector(".play-ic"), pauseIc = $("play").querySelector(".pause-ic"), playLbl = $("playLabel");
  if (playIc && pauseIc && playLbl) {
    playIc.toggleAttribute("hidden", isPlaying);
    pauseIc.toggleAttribute("hidden", !isPlaying);
    playLbl.textContent = isPlaying ? "مکث" : (reader.paused ? "ادامه" : "خواندن");
  } else {
    $("play").textContent = isPlaying ? "❚❚ مکث" : (reader.paused ? "▶ ادامه" : "▶ خواندن");
  }
  $("stop").disabled = !reader.active;
  $("sentPrev").disabled = $("sentAgain").disabled = $("sentNext").disabled = !reader.active;
  if ($("stepBack")) $("stepBack").disabled = $("stepFwd").disabled = $("paraAgain").disabled = !reader.active;
  if (window.fitDock) window.fitDock();
  tellNowPlaying();
  const waiting = !!readingWaitText && ((reader.active && !reader.paused) || !!reader.pendingTarget);
  document.body.classList.toggle("is-waiting", waiting);
  const state = waiting ? readingWaitText : (reader.paused ? (readingPauseReason || "خواندن مکث شده") : reader.active ? "در حال خواندن" : "آماده‌ی خواندن");
  if ($("readingState").textContent !== state) $("readingState").textContent = state;
  $("readingState").setAttribute("aria-busy", String(waiting));
  if (window.syncTypeControls) window.syncTypeControls(reader.active ? state : "");
}
// a big mouse pointer for people who see badly: drawn here as pictures (black arrow with a white edge; yellow over things that can be pressed)
let cursorUrls = [], lastCursorSize = "";
function applyCursor(size) {
  // (a phone has no mouse: no pointer to make bigger, and no setting for it)
  if (/Android|iPhone|iPad/i.test(navigator.userAgent)) { $("cursorField").hidden = true; size = "normal"; }
  if (size === lastCursorSize) return;
  lastCursorSize = size;
  cursorUrls.forEach(u => URL.revokeObjectURL(u)); cursorUrls = [];
  const px = size === "huge" ? 56 : size === "large" ? 40 : 0, root = document.documentElement;
  if (!px) { root.style.removeProperty("--cur"); root.style.removeProperty("--cur-hand"); return; }
  const mk = (fill) => {
    const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="${px}" height="${px}" viewBox="0 0 24 24"><path d="M3 2 L3 20 L8 15.5 L11.5 22.5 L14.5 21 L11 14.2 L18 14 Z" fill="${fill}" stroke="${fill === "#000" ? "#fff" : "#000"}" stroke-width="1.6" stroke-linejoin="round"/></svg>`;
    const u = URL.createObjectURL(new Blob([svg], { type: "image/svg+xml" })); cursorUrls.push(u); return u;
  };
  const hot = Math.round(px * 3 / 24), hot2 = Math.round(px * 2 / 24);
  root.style.setProperty("--cur", `url(${mk("#000")}) ${hot} ${hot2}, auto`);
  root.style.setProperty("--cur-hand", `url(${mk("#FFE600")}) ${hot} ${hot2}, pointer`);
}
const sleep = ms => new Promise(r => setTimeout(r, ms));

// «این صفحه اول آماده شود»: the sound of a whole page is made before any of it is heard, for a computer that makes speech
// more slowly than it is said. Each next page the same way, while the one before is still being heard. A very long page (a
// chapter of an EPUB) starts after five minutes of sound: more would fill the memory.
const PAGE_PREP_SECONDS = 300;
async function preparePage(run) {
  const page = reader.queue[reader.next].page, first = reader.next === 0;
  let k = reader.next, seconds = 0;
  while (reader.run === run && seconds < PAGE_PREP_SECONDS) {
    if (reader.restarting) { await sleep(200); continue; }
    const q = reader.queue[k];
    if (!q || q.page !== page) {
      if (!reader.partial[page]) break;
      // still being translated: wait for its next paragraphs
      const r = await pageSoFar(page);
      if (reader.run !== run) return;
      const old = reader.pageParas[page] || [];
      if (r.paragraphs.length > old.length) {
        if (castOn()) { await findCast(page, r.paragraphs); if (reader.run !== run) return; }
        reader.pageParas[page] = r.paragraphs;
        reader.queue.push(...piecesFor(page, r.paragraphs, old.length));
      }
      if (r.done) reader.partial[page] = false;
      growPage(page, r.paragraphs, r.done);
      if (!r.done && r.paragraphs.length <= old.length) await sleep(600);
      continue;
    }
    if (first || reader.lastEnd <= actx.currentTime + 0.08) {
      const all = reader.queue.filter(u => u.page === page), letters = a => a.reduce((n, u) => n + u.text.length, 0);
      const done = letters(all.slice(0, all.indexOf(q))) / Math.max(1, letters(all));
      setReadingWait(`در حال آماده‌سازی همه‌ی صفحه‌ی ${fa(page)} پیش از خواندن…`, reader.partial[page] ? -1 : Math.round(done * 100));
    }
    for (let j = 1; j <= 6; j++) if (reader.queue[k + j]) speechBuffer(reader.queue[k + j].text, run, false, reader.queue[k + j].near).catch(() => {});
    try { q.buf = await speechBuffer(q.text, run, true, q.near); }
    catch (e) { if (reader.run === run && isDropped(e)) { await sleep(100); continue; } throw e; }
    if (reader.run !== run) { q.buf = null; return; }
    seconds += q.buf.duration + (q.pause || 0); k++;
  }
}

// fromOff: start at the sentence holding this offset of paragraph i (a click on it); the book's
// name is said only when reading starts at the very beginning
async function readFrom(i, fromOff = 0, opts = {}) {
  stopReading(!!opts.keepPending);
  if (!S.doc) return;
  ensureAudio();
  const run = ++reader.run;
  Object.assign(reader, { active: true, paused: false, queue: piecesFor(S.page, S.paras, i, fromOff, soundSoon(opts.readAhead)), next: 0,
    playing: [], lastEnd: 0, lastPage: S.page, sources: [] });
  if (reader.queue[0]) reader.queue[0].pause = 0;
  toneAt = { doc: null, page: 0 };  // (where reading starts is not a page turn: no sound for it)
  reader.pageParas = { [S.page]: S.paras };
  // pages still being translated: their new paragraphs are read before going on
  reader.partial = { [S.page]: S.pageDone === false };
  setPlayButton();
  setReadingWait(opts.reason || "در حال ساختن صدای جمله‌ی اول…");
  requestAnimationFrame(() => tick(run));
  // the pages whose sound is ready, or was not to be waited for (a step, or a new voice in the middle of the reading)
  const prepared = new Set(opts.readAhead === "now" ? [S.page] : []);
  const doc = S.doc;
  let ended = false, heardOut = false;
  try {
    // (who speaks on this page; until then the queue is the narrator's alone)
    if (castOn()) {
      const page = S.page, paras = S.paras;
      await findCast(page, paras);
      if (reader.run !== run) return;
      reader.queue = piecesFor(page, paras, i, fromOff, soundSoon(opts.readAhead));
      if (reader.queue[0]) reader.queue[0].pause = 0;
    }
    while (reader.run === run) {
      // read on into the next page, prepared before this one ends
      // (a translated page is asked for earlier: it may still be being translated)
      const ahead = reader.queue.length - reader.next < (translating() ? 12 : 4);
      let starved = false;  // nothing left to read until more is translated
      // (asked at most about once a second)
      const mayAsk = Date.now() - (reader.asked || 0) > 800;
      if (ahead && reader.partial[reader.lastPage] && (mayAsk || reader.next >= reader.queue.length)) {
        reader.asked = Date.now();
        // the page is still being translated: take the paragraphs done since
        const n = reader.lastPage, r = await pageSoFar(n);
        if (reader.run !== run) return;
        const old = reader.pageParas[n] || [];
        if (r.paragraphs.length > old.length) {
          if (castOn()) { await findCast(n, r.paragraphs); if (reader.run !== run) return; }
          reader.pageParas[n] = r.paragraphs;
          reader.queue.push(...piecesFor(n, r.paragraphs, old.length));
        }
        if (r.done) reader.partial[n] = false;
        growPage(n, r.paragraphs, r.done);
        if (r.paragraphs.length > old.length || r.done) continue;
        starved = reader.next >= reader.queue.length;
      } else if (ahead && !reader.partial[reader.lastPage] && S.settings.autoNext && reader.lastPage < S.doc.pages && (mayAsk || reader.next >= reader.queue.length)) {
        reader.asked = Date.now();
        const n = reader.lastPage + 1;
        let paras, done = true;
        if (translating()) { const r = await pageSoFar(n); paras = r.paragraphs; done = r.done; }
        else paras = await getParas(n);
        if (reader.run !== run) return;
        if (paras.length || done) {
          if (castOn()) { await findCast(n, paras); if (reader.run !== run) return; }
          reader.pageParas[n] = paras; reader.lastPage = n; reader.partial[n] = !done;
          reader.queue.push(...piecesFor(n, paras, 0));
          continue;
        }
        starved = reader.next >= reader.queue.length;
      }
      if (starved) { setReadingWait("در حال ترجمه‌ی آفلاین ادامه‌ی صفحه…"); await sleep(600); continue; }
      if (reader.next >= reader.queue.length) {
        // the last page has been read: say so, so the listener knows the book is finished
        if (!ended && reader.lastPage >= S.doc.pages && !S.doc.isTyped) {
          ended = true;
          reader.queue.push({ page: reader.lastPage, p: -1, start: 0, end: 0, text: "پایان متن.", pause: 1.2 });
          continue;
        }
        setReadingWait("");
        while (reader.run === run && actx.currentTime < reader.lastEnd) await sleep(200);
        heardOut = ended;
        break;
      }
      // stay well ahead of what is being heard, so a sentence the voice has to make again
      // (a retry takes a few seconds) never leaves a gap; prepare the following pieces too
      // (and nothing new is asked for while a change of voice waits for its first sentences: they go first)
      if (reader.lastEnd - actx.currentTime > 45 || reader.restarting) { await sleep(200); continue; }
      const piece = reader.queue[reader.next];
      // the sleep timer's «پایان این فصل»: what is scheduled is heard to its end, then the reading pauses before the chapter
      if (sleepTimer.untilPage && piece.page >= sleepTimer.untilPage && piece.p >= 0 && reader.next > 0) {
        while (reader.run === run && !reader.paused && actx.currentTime < reader.lastEnd) await sleep(150);
        if (reader.run !== run) return;
        if (sleepTimer.untilPage) {
          if (piece.page !== S.page && reader.pageParas[piece.page]) showPage(piece.page, reader.pageParas[piece.page], !reader.partial[piece.page]);
          sleepNow();
        }
      }
      if (S.settings.readAhead === "page" && piece.p >= 0 && !prepared.has(piece.page)) {
        prepared.add(piece.page);
        await preparePage(run);
        if (reader.run !== run) return;
        continue;
      }
      if (reader.next === 0) setReadingWait(opts.reason || "در حال ساختن صدای جمله‌ی اول…");
      else if (reader.lastEnd <= actx.currentTime + 0.08) setReadingWait("در حال آماده‌سازی جمله‌ی بعدی برای ادامه‌ی روان… (پردازش آفلاین روی دستگاه)");
      const lowBuffer = reader.next < 3 || (reader.lastEnd - actx.currentTime) < 10;
      const bufP = piece.buf ? Promise.resolve(piece.buf) : speechBuffer(piece.text, run, lowBuffer, piece.near);
      const lookahead = S.settings.smoothBuffer === "extra" ? 8 : 6;
      for (let k = 1; k <= lookahead; k++) if (reader.queue[reader.next + k] && !reader.queue[reader.next + k].buf) speechBuffer(reader.queue[reader.next + k].text, run, reader.next + k < 4, reader.queue[reader.next + k].near).catch(() => {});
      // On older laptops/PCs with "smoothBuffer: extra", pre-buffer the first 3 clauses before starting audio
      if (reader.next === 0 && !piece.buf && S.settings.smoothBuffer === "extra" && !(S.doc && S.doc.isTyped)) {
        const target = Math.min(3, reader.queue.length);
        let ready = 0;
        const warms = [];
        for (let k = 0; k < target; k++) {
          warms.push(speechBuffer(reader.queue[k].text, run, true, reader.queue[k].near).then(() => {
            ready++;
            if (reader.run === run && ready < target) setReadingWait(`در حال آماده‌سازی برای خواندنِ بی‌وقفه… (${fa(ready)} از ${fa(target)} جمله)`, Math.round((ready / target) * 100));
          }).catch(() => {}));
        }
        await Promise.race([Promise.all(warms), sleep(12000)]);
        if (reader.run !== run) return;
      }
      let buf;
      // (a sentence dropped because the voice changed is asked for again, in the new voice)
      try { buf = await bufP; } catch (e) { if (reader.run === run && isDropped(e)) { await sleep(100); continue; } throw e; }
      if (reader.run !== run) return;
      setReadingWait("");
      reader.playing = reader.playing.filter(u => u.t1 > actx.currentTime);
      const src = actx.createBufferSource();
      src.buffer = buf; src.connect(readOut());
      const t0 = Math.max(actx.currentTime + 0.05, reader.lastEnd + pauseBefore(piece, reader.next));
      src.start(t0);
      Object.assign(piece, { t0, t1: t0 + buf.duration });
      reader.sources.push(src); reader.playing.push(piece);
      noteHeard(piece);
      // a played sentence lets go of its sound (about 1 MB) and its words on screen: kept, they
      // added up over a long book until WebKit stopped the page (after about 50 pages)
      src.onended = () => {
        const k = reader.sources.indexOf(src);
        if (k >= 0) reader.sources.splice(k, 1);
        try { src.buffer = null; } catch (e) {}
        piece.buf = null; piece.words = null; piece.para = null; piece.weights = null;
      };
      reader.lastEnd = piece.t1; reader.next++;
    }
  } catch (e) { if (reader.run === run) toast(errorText(e)); }
  if (reader.run !== run) return;
  stopReading();
  if (heardOut) playlistGoesOn(doc);
}

// Previous (-1), same again (0) or next (+1) sentence: the three buttons beside «خواندن», Shift+arrow keys and, on a phone, a
// headphone's or the lock screen's next/previous (android.js replaces this one: there the phone's reading service does it).
// Like a music player: «previous» near the start of a sentence goes back one; later in it, it says this one again first.
// All the jumps look up their place in pages that may have to be read first (a scan: some seconds). Meanwhile the reader may
// stop, go elsewhere or shut the book: then the answer is about another place, and it is dropped without a word.
const sameReading = () => { const doc = S.doc, run = reader.run; return () => S.doc === doc && reader.run === run; };
const ifSame = async (same, answer) => { const a = await answer; if (!same()) throw new Error("skipped"); return a; };
const goesOn = same => { if (!same()) throw new Error("skipped"); };
const jumpFailed = e => { if (!isDropped(e)) toast(errorText(e)); };
let skipping = false;
window.skipSentence = async function (dir) {
  if (!S.doc || !reader.active || skipping) return;
  skipping = true;
  const doc = S.doc, same = sameReading();
  try {
    const way = Math.sign(dir), now = actx ? actx.currentTime : 0;
    // (in the pause after a sentence, where these buttons are mostly pressed: the one just heard. It was the last one prepared, up to
    // 45 seconds further on)
    const piece = pieceNow();
    if (!piece || piece.p < 0) return;
    const speakable = s => /[\p{L}\p{N}]/u.test(s.text);
    const parasOf = async n => goesOn(same) || reader.pageParas[n] || (n === S.page ? S.paras : (translating() ? (await ifSame(same, pageSoFar(n))).paragraphs : await ifSame(same, getParas(n))));
    const sentencesOf = async n => (await parasOf(n)).map(p => spokenSentences(p).filter(speakable));
    const here = await sentencesOf(piece.page);
    const own = here[piece.p] || [];
    let idx = 0;
    own.forEach((s, k) => { if (s.start <= piece.start) idx = k; });
    let page = piece.page, para = piece.p, start = own.length ? own[idx].start : piece.start, found = way === 0;
    if (way > 0) {
      if (idx + 1 < own.length) { start = own[idx + 1].start; found = true; }
      for (let p = para + 1; !found && p < here.length; p++) if (here[p].length) { para = p; start = here[p][0].start; found = true; }
      for (let n = page + 1; !found && n <= doc.pages && n <= page + 4; n++) {
        const next = await sentencesOf(n);
        for (let p = 0; !found && p < next.length; p++) if (next[p].length) { para = p; start = next[p][0].start; page = n; found = true; }
      }
      if (!found) return;  // the last sentence of the book
    } else if (way < 0 && own.length && piece.start <= own[idx].start && now - piece.t0 <= 2) {
      if (idx > 0) { start = own[idx - 1].start; found = true; }
      for (let p = para - 1; !found && p >= 0; p--) if (here[p].length) { para = p; start = here[p][here[p].length - 1].start; found = true; }
      for (let n = page - 1; !found && n >= 1 && n >= piece.page - 4; n--) {
        const before = await sentencesOf(n);
        for (let p = before.length - 1; !found && p >= 0; p--) if (before[p].length) { para = p; start = before[p][before[p].length - 1].start; page = n; found = true; }
      }
    }
    if (!same() || !reader.active) return;
    if (page !== S.page) showPage(page, await parasOf(page), !(translating() && reader.partial && reader.partial[page]));
    readFrom(para, start, { reason: way > 0 ? "رفتن به جمله‌ی بعد…" : way < 0 ? "رفتن به جمله‌ی قبل…" : "تکرار جمله…", readAhead: "now" });
  } catch (e) { jumpFailed(e); }
  finally { skipping = false; }
};
// What was heard, in the order of the text: each sentence with the stretch of the audio clock it played in. Going back
// and hearing a part again replaces that part here, so «back» pressed twice goes twice as far back in the text.
// where the reading begins again at a piece: with «تکرار جمله» at the beginning of its sentence, which is said whole each time
const againFrom = q => repeatTimes() > 1 ? q.sentence ?? q.start : q.start;
function noteHeard(piece) {
  if (!S.doc || piece.p < 0) return;
  // (the same sentence said again is heard after itself)
  if (!piece.again) for (let k = heard.length - 1; k >= 0; k--) if (heard[k].doc !== S.doc || textOrder(heard[k], piece) >= 0) heard.splice(k, 1);
  heard.push({ doc: S.doc, run: reader.run, page: piece.page, p: piece.p, start: piece.start, sentence: piece.sentence, t0: piece.t0, t1: piece.t1, chars: (String(piece.text || "").match(/[\p{L}\p{N}]/gu) || []).length });
  turnSoundFor(piece);
  if (heard.length > 120) heard.splice(0, heard.length - 120);
}
// What the back and forward buttons skip (the setting «backStep»): seconds, or -1 a paragraph, -2 a page, -3 a chapter
function skipUnit() { const u = Number(S.settings && S.settings.backStep); return [5, 10, 15, 30, 60, -1, -2, -3].includes(u) ? u : 15; }
function skipWords(u) { return u > 0 ? fa(u) + " ثانیه" : u === -1 ? "یک بند" : u === -2 ? "یک صفحه" : "یک فصل"; }
// the piece being heard now (or the last one heard)
function pieceNow() {
  // (on a phone the reading service says where it is)
  const native = reader.nativePosition;
  if (native && native.para >= 0) return { page: native.page, p: native.para, start: native.start, end: native.end };
  const now = actx ? actx.currentTime : 0;
  // (a reading just started, not yet heard: where it starts; what was heard before it, in an earlier run, is elsewhere)
  const first = reader.playing[0];
  const mine = heard.filter(h => h.doc === S.doc && h.run === reader.run && h.t0 <= now).pop();
  return reader.playing.find(u => now >= u.t0 && now < u.t1) || (first && now < first.t0 ? first : null) || mine
    || (reader.active ? reader.queue[0] : null) || heard.filter(h => h.doc === S.doc && h.t0 <= now).pop() || null;
}
async function readAt(page, para, start, reason) {
  if (!S.doc) return;
  if (page !== S.page) {
    const doc = S.doc, same = sameReading();
    if (reader.active) {
      try { showPage(page, reader.pageParas && reader.pageParas[page] || await ifSame(same, getParas(page)), true); } catch (e) { return jumpFailed(e); }
    } else {
      await loadPage(page);
      if (S.doc !== doc || S.page !== page) return;
    }
  }
  readFrom(para, start, { reason, readAhead: "now" });
}
const parasOfPage = async (n, same) => goesOn(same) || (reader.pageParas && reader.pageParas[n]) || (n === S.page ? S.paras : await ifSame(same, getParas(n)));
// a paragraph, page or chapter back (-1) or on (+1); near the start of one, «back» goes to the one before
async function skipBlock(way) {
  const u = skipUnit(), piece = pieceNow(), doc = S.doc, same = sameReading();
  if (!piece || piece.p < 0) return;
  const now = actx ? actx.currentTime : 0, early = (piece.t0 !== undefined ? now - piece.t0 : 99) <= 2.5 && piece.start === 0;
  if (u === -1) {
    if (way < 0 && !early) return readAt(piece.page, piece.p, 0, "از اول همین بند…");
    let page = piece.page, p = piece.p + way, paras = await parasOfPage(page, same);
    while (p < 0 || p >= paras.length || !/[\p{L}\p{N}]/u.test(paras[p] || "")) {
      if (p < 0) { if (page <= 1) return readAt(1, 0, 0, "آغاز کتاب…"); page--; paras = await parasOfPage(page, same); p = paras.length - 1; }
      else if (p >= paras.length) { if (page >= doc.pages) return toast("این آخرین بند کتاب است."); page++; paras = await parasOfPage(page, same); p = 0; }
      else p += way;
    }
    return readAt(page, p, 0, way < 0 ? "بند قبل…" : "بند بعد…");
  }
  if (u === -2) {
    const atTop = piece.p === 0 && early;
    const page = way > 0 ? piece.page + 1 : (atTop ? piece.page - 1 : piece.page);
    if (page > doc.pages) return toast("این آخرین صفحه‌ی کتاب است.");
    return readAt(Math.max(1, page), 0, 0, `صفحه‌ی ${fa(Math.max(1, page))}…`);
  }
  return window.jumpChapter(way);
}
// a chapter back or on: the book's own list (or the one found in its printed contents)
window.jumpChapter = async function (way) {
  if (!S.doc) return;
  const doc = S.doc, { list } = await loadChapters();
  if (S.doc !== doc) return;
  const pages = [...new Set(list.map(c => c.page | 0).filter(n => n >= 1 && n <= doc.pages))].sort((a, b) => a - b);
  if (pages.length < 2) return toast("فصل‌های این کتاب پیدا نشد.");
  const piece = reader.active ? pieceNow() : null, here = piece ? piece.page : S.page;
  const intoIt = !!piece && (piece.p > 0 || piece.start > 0);
  let target;
  if (way > 0) target = pages.find(n => n > here);
  else { const cur = pages.filter(n => n <= here).pop(); target = (cur && (cur < here || intoIt)) ? cur : pages.filter(n => n < here).pop(); }
  if (!target) return toast(way > 0 ? "این آخرین فصل کتاب است." : "این اولین فصل کتاب است.");
  const title = (list.find(c => (c.page | 0) === target) || {}).title || "";
  announce(`فصل ${title ? "«" + title + "»" : ""}، صفحه‌ی ${fa(target)}`);
  if (reader.active) readAt(target, 0, 0, "رفتن به فصل…");
  else await loadPage(target);
};
// «back N seconds»: the sentence that was being heard N seconds of listening ago (pauses not counted), from its start
window.stepBack = async function () {
  if (!S.doc || !reader.active || skipping) return;
  if (skipUnit() < 0) { skipping = true; try { await skipBlock(-1); } catch (e) { jumpFailed(e); } finally { skipping = false; } return; }
  skipping = true;
  const same = sameReading();
  try {
    const now = actx ? actx.currentTime : 0, step = skipUnit();
    const list = heard.filter(h => h.doc === S.doc && h.run === reader.run && h.t0 <= now);
    const piece = list.length ? list[list.length - 1] : pieceNow();
    if (!piece || piece.p < 0) return;
    let k = list.length - 1, left = step - (list.length ? Math.max(0, Math.min(now, piece.t1) - piece.t0) : 0);
    while (left > 0 && k > 0) { k--; left -= list[k].t1 - list[k].t0; }
    let at = list.length ? list[Math.max(0, k)] : piece;
    if (left > 0) {
      // (more than was heard here: on back through the text, sentence by sentence, at this book's reading speed)
      const done = heard.filter(h => h.doc === S.doc && h.t1 <= now && h.chars);
      const secs = done.reduce((a, h) => a + (h.t1 - h.t0), 0), chars = done.reduce((a, h) => a + h.chars, 0);
      const rate = secs > 4 && chars > 20 ? chars / secs : 13 * (Number(S.settings.speed) || 1);
      let page = at.page, p = at.p, before = at.start;
      for (let guard = 0; guard < 400 && left > 0; guard++) {
        const paras = await parasOfPage(page, same);
        if (p >= paras.length) p = paras.length - 1;
        for (; p >= 0 && left > 0; p--, before = Infinity) {
          const ss = spokenSentences(paras[p] || "").filter(s => /[\p{L}\p{N}]/u.test(s.text) && s.start < before).reverse();
          for (const s of ss) { left -= (s.text.match(/[\p{L}\p{N}]/gu) || []).length / rate + 0.35; at = { page, p, start: s.start }; if (left <= 0) break; }
        }
        if (left <= 0 || page <= 1) break;
        page--; p = Infinity; before = Infinity;
      }
    }
    const paras = await parasOfPage(at.page, same);
    if (!same() || !reader.active) return;
    if (at.page !== S.page) showPage(at.page, paras, true);
    readFrom(at.p, againFrom(at), { reason: `برگشت ${fa(step)} ثانیه به عقب…`, readAhead: "now" });
  } catch (e) { jumpFailed(e); }
  finally { skipping = false; }
};
// «forward N seconds»: what is ahead is not heard yet, so its length is reckoned from how fast this book has been
// read so far (letters a second), sentence by sentence, from the one being heard
window.stepFwd = async function () {
  if (!S.doc || !reader.active || skipping) return;
  skipping = true;
  const doc = S.doc, same = sameReading();
  try {
    if (skipUnit() < 0) { await skipBlock(1); return; }
    const piece = pieceNow();
    if (!piece || piece.p < 0) return;
    const now = actx ? actx.currentTime : 0, step = skipUnit();
    const done = heard.filter(h => h.doc === S.doc && h.t1 <= now && h.chars);
    const secs = done.reduce((a, h) => a + (h.t1 - h.t0), 0), chars = done.reduce((a, h) => a + h.chars, 0);
    const rate = secs > 4 && chars > 20 ? chars / secs : 13 * (Number(S.settings.speed) || 1);
    const speakable = s => /[\p{L}\p{N}]/u.test(s.text);
    let left = step - Math.max(0, (piece.t1 || now) - now);
    let page = piece.page, p = piece.p, start = piece.start, found = null;
    for (let guard = 0; guard < 400 && !found; guard++) {
      const paras = await parasOfPage(page, same);
      for (; p < paras.length && !found; p++, start = -1) {
        for (const s of spokenSentences(paras[p]).filter(speakable)) {
          if (s.start <= start) continue;
          if (left <= 0) { found = { page, p, start: s.start }; break; }
          left -= (s.text.match(/[\p{L}\p{N}]/gu) || []).length / rate + 0.35;
        }
      }
      if (found) break;
      if (page >= doc.pages) return toast("به پایان کتاب رسیده‌اید.");
      page++; p = 0; start = -1;
    }
    if (!found) return;
    await readAt(found.page, found.p, found.start, `رفتن ${fa(step)} ثانیه به جلو…`);
  } catch (e) { jumpFailed(e); }
  finally { skipping = false; }
};
$("stepFwd").onclick = () => window.stepFwd();
// the paragraph being read, again from its first word
window.replayParagraph = async function () {
  if (!S.doc || !reader.active || skipping) return;
  const piece = pieceNow();
  if (!piece || piece.p < 0) return;
  skipping = true;
  try {
    const paras = await parasOfPage(piece.page, sameReading());
    if (piece.page !== S.page) showPage(piece.page, paras, true);
    readFrom(piece.p, 0, { reason: "خواندن دوباره‌ی این بند…", readAhead: "now" });
  } catch (e) { jumpFailed(e); }
  finally { skipping = false; }
};
$("stepBack").onclick = () => window.stepBack();
$("paraAgain").onclick = () => window.replayParagraph();
$("sentPrev").onclick = () => window.skipSentence(-1);
$("sentAgain").onclick = () => window.skipSentence(0);
$("sentNext").onclick = () => window.skipSentence(1);

// Follow the voice on screen: switch pages, light up the sentence and the word being read.
function tick(run) {
  if (reader.run !== run || !reader.active) return;
  requestAnimationFrame(() => tick(run));
  if (!actx || reader.paused) return;
  const now = actx.currentTime;
  const piece = reader.playing.find(u => now >= u.t0 && now < u.t1) || null;
  if (!piece) return;
  if (reader.pendingTarget) window.clearPendingStart();
  if (piece.page !== S.page) showPage(piece.page, reader.pageParas[piece.page], !reader.partial[piece.page]);
  // the sleep timer's «پایان این فصل»: the first sentence of the next chapter has begun (it was already planned): pause on it (on its page)
  if (sleepTimer.untilPage && piece.page >= sleepTimer.untilPage && piece.p >= 0) { sleepNow(); return; }
  // the sentence's word spans and their weights are looked up once, not on every frame
  if (!piece.words || !piece.words[0] || !piece.words[0].isConnected) {
    const para = document.querySelector(`.text p[data-i="${piece.p}"]`);
    if (!para) return;
    piece.para = para;
    piece.words = [...para.querySelectorAll(".w")].filter(w => +w.dataset.s >= piece.start && +w.dataset.s < piece.end);
    // time inside the sentence is shared out by word length; punctuation adds a little pause
    piece.weights = piece.words.map(w => w.textContent.length + 1.5 + (/[.!?؟،؛:,]$/.test(w.textContent) ? 3 : 0));
    piece.total = piece.weights.reduce((a, b) => a + b, 0);
  }
  const para = piece.para, words = piece.words;
  if (!words.length) return;
  let pos = (now - piece.t0) / (piece.t1 - piece.t0) * piece.total, curIdx = words.length - 1, cur = words[curIdx];
  for (let k = 0; k < words.length; k++) { pos -= piece.weights[k]; if (pos < 0) { curIdx = k; cur = words[k]; break; } }
  if (reader.shownPiece !== piece || !para.classList.contains("reading")) {
    document.querySelectorAll(".text .sent").forEach(w => w.classList.remove("sent"));
    document.querySelectorAll(".text p.reading").forEach(p => p.classList.remove("reading"));
    para.classList.add("reading");
    words.forEach(w => w.classList.add("sent"));
    reader.shownPiece = piece;
    showCaption(words);
  }
  if (reader.shownWord !== cur) {
    if (reader.shownWord) reader.shownWord.classList.remove("now");
    cur.classList.add("now");
    reader.shownWord = cur;
    placeLineFocus(cur); followCaption(curIdx);
    if (S.view === "text") {
      const r = cur.getBoundingClientRect(), top = $("textView").closest("main").getBoundingClientRect().top;
      // (the floating player sits over the bottom of the window: the word is followed before it goes under the player, not 80% down)
      const dock = $("docTools"), dockH = dock && !dock.hidden ? dock.getBoundingClientRect().height : 0;
      const bottomLimit = Math.min(innerHeight * 0.8, innerHeight - dockH - 24);
      const offCentre = !!S.settings.centerWord && Math.abs((r.top + r.bottom) / 2 - innerHeight / 2) > r.height * 1.2;
      if (offCentre || r.top < innerHeight * 0.25 || r.bottom > bottomLimit || r.top < top)
        cur.scrollIntoView({ block: "center", behavior: matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth" });
    }
  }
  if (S.view === "page" && window.updatePageLiveHighlight) {
    const frac = Math.min(0.999, Math.max(0, (now - piece.t0) / Math.max(0.01, piece.t1 - piece.t0)));
    window.updatePageLiveHighlight(piece.page, piece.p, piece.start, piece.end, cur ? cur.textContent : "", frac, curIdx, words.length);
  }
}
// the sentence being read, in large type (accessibility page)
function showCaption(words) {
  if (!S.settings.captionOn) return;
  const c = $("caption"), t = words.map(w => w.textContent).join(" ");
  if (c.textContent !== t) c.replaceChildren(...words.flatMap((w, k) => [k ? " " : "", Object.assign(document.createElement("span"), { textContent: w.textContent })]));
  c.hidden = false; c.scrollTop = 0;
  const bar = document.querySelector(".bar");
  c.style.top = (bar ? Math.round(bar.getBoundingClientRect().bottom) : 0) + "px"; // under the top bar, never behind it
}
// (a sentence longer than its box: the line being read comes to the top of it)
function followCaption(k) {
  const c = $("caption"), w = !c.hidden && c.children[k];
  if (!w) return;
  const at = w.getBoundingClientRect(), box = c.getBoundingClientRect(), pad = 14;
  if (at.bottom > box.bottom - 4 || at.top < box.top) c.scrollTop += at.top - box.top - pad;
}
function clearReadingMarks() {
  document.querySelectorAll(".text .sent, .text .now").forEach(w => w.classList.remove("sent", "now"));
  document.querySelectorAll(".text p.reading").forEach(p => p.classList.remove("reading"));
  reader.shownWord = null; reader.shownPiece = null;
  $("caption").hidden = true;
  placeLineFocus();
  if (window.clearPageLiveHighlight) window.clearPageLiveHighlight(true);
}
function stopReading(keepPending = false) {
  if (reader.active) rememberPlace();
  // what was planned but not yet heard is not part of what was heard
  if (actx) {
    const now = actx.currentTime;
    for (let k = heard.length - 1; k >= 0; k--) {
      if (heard[k].t0 >= now) heard.splice(k, 1); else if (heard[k].t1 > now) heard[k].t1 = now;
    }
  }
  reader.run++; reader.active = false; reader.paused = false;
  reader.sources.forEach(s => { try { s.stop(); } catch (e) {} });
  reader.sources = []; reader.playing = [];
  (reader.queue || []).forEach(q => { q.buf = null; });
  if (actx && actx.state === "suspended") actx.resume();
  audio.pause(); hush();
  clearReadingMarks();
  if (!keepPending && window.clearPendingStart) window.clearPendingStart();
  setPlayButton();
}
// where reading was when a file export stopped it
let resumeAt = null;
function startReading() {
  const r = resumeAt;
  resumeAt = null;
  if (r && r.doc === S.doc.id && r.page === S.page && r.p < S.paras.length) readFrom(r.p, r.start);
  else readFrom(0);
}
$("play").onclick = () => {
  if (!S.doc || !S.paras.length) return toast("متنی برای خواندن نیست.");
  ensureAudio();
  if (reader.active && !reader.paused) { readingPauseReason = ""; rememberPlace(); actx.suspend(); reader.paused = true; return setPlayButton(); }
  if (reader.paused) { readingPauseReason = ""; reader.paused = false; actx.resume(); return setPlayButton(); }
  startReading();
};
$("stop").onclick = () => stopReading(false);
let pendingClickT = null;
$("textView").addEventListener("click", e => {
  const p = e.target.closest("p[data-i]");
  // (editing: a tap on a paragraph opens its window; a selected word is left for the «change the word» button)
  if (S.editing) return;
  if (!p) return;
  if (e.detail > 1) {
    clearTimeout(pendingClickT);
    if (reader.pendingTarget && !reader.pendingTarget.started) window.clearPendingStart();
    return;
  }
  ensureAudio();
  // from the sentence clicked (the word's offset; between words, the paragraph's start)
  const w = e.target.closest(".w"), paraIdx = +p.dataset.i, off = w ? +w.dataset.s : 0;
  // If user taps the exact same word again while we are already preparing to read from it,
  // confirm visually instead of cancelling & restarting synthesis!
  const pt = reader.pendingTarget;
  if (pt && pt.page === S.page && pt.para === paraIdx && pt.start === off && pt.started && reader.active) {
    if (w) { w.classList.remove("pending-pulse"); void w.offsetWidth; w.classList.add("pending-pulse"); }
    if (window.setReadingWait) window.setReadingWait("انتخاب شد؛ در حال آماده‌سازی صدا از همین‌جا…");
    return;
  }
  const id = S.doc && S.doc.id, page = S.page, seq = S.loadSeq;
  const startReason = "در حال شروع خواندن از کلمه‌ی انتخاب‌شده…";
  window.markPendingStart(paraIdx, off, w, startReason);
  clearTimeout(pendingClickT);
  // Brief 220ms guard: a double-click selects a word (to fix its pronunciation) instead of reading
  pendingClickT = setTimeout(() => {
    if (S.doc && S.doc.id === id && S.page === page && S.loadSeq === seq && p.isConnected && !getSelection().toString()) {
      if (reader.pendingTarget) reader.pendingTarget.started = true;
      readFrom(paraIdx, off, { reason: startReason, keepPending: true });
    } else if (reader.pendingTarget && !reader.pendingTarget.started) {
      window.clearPendingStart();
    }
  }, 220);
});
$("textView").addEventListener("keydown", e => {
  const p = e.target.closest("p[data-i]");
  if (!p || S.editing || e.target.isContentEditable || e.ctrlKey || e.metaKey || e.altKey || e.shiftKey) return;
  const paragraphs = [...$("textView").querySelectorAll("p[data-i]")];
  const i = paragraphs.indexOf(p);
  const next = e.key === "ArrowDown" ? Math.min(i + 1, paragraphs.length - 1)
    : e.key === "ArrowUp" ? Math.max(i - 1, 0)
    : e.key === "Home" ? 0 : e.key === "End" ? paragraphs.length - 1 : -1;
  if (next >= 0) {
    e.preventDefault();
    paragraphs.forEach((el, at) => el.tabIndex = at === next ? 0 : -1);
    paragraphs[next].focus();
  } else if (e.key === "Enter") {
    e.preventDefault(); ensureAudio(); readFrom(+p.dataset.i);
  }
});

/* ---------------- MP3, and PDF of the translation (the same dialog) ---------------- */
/* ---------------- how long the book takes to listen to ----------------
   From the letters on each page (the core counts them, /api/lengths) and the voice's pace: about 9.6 letters a second at 100 %
   with the pauses between paragraphs (measured: a book page of 1,362 letters made 143 s of sound). A translated book is read in Farsi, about 0.8 times as many letters as the
   source (measured on a Dutch novel). Pages not read yet (scans) count as the average of the others. */
const LETTERS_PER_SECOND = 9.6, TRANSLATED_LETTERS = 0.8;
function durText(sec, exact) {
  if (!(sec > 0)) return "";
  if (sec < 50 && !exact) return "کمتر از یک دقیقه";
  const h = Math.floor(sec / 3600), m = Math.floor((sec % 3600) / 60), s = Math.round(sec % 60);
  if (exact) {
    if (h > 0) return fa(h) + " ساعت" + (m > 0 ? " و " + fa(m) + " دقیقه" : "");
    if (m > 0) return fa(m) + " دقیقه" + (s > 0 ? " و " + fa(s) + " ثانیه" : "");
    return fa(Math.max(1, s)) + " ثانیه";
  }
  const mr = Math.round((sec % 3600) / 60);
  return "حدود " + (h ? fa(h) + " ساعت" + (mr ? " و " + fa(mr) + " دقیقه" : "") : fa(Math.max(1, mr)) + " دقیقه");
}
async function loadLengths() {
  const d = S.doc;
  S.letters = null; S.seenLetters = {};
  try {
    const r = await jget(`/api/lengths?doc=${d.id}&rev=${!!S.settings.reversed}&yeh=${!!S.settings.persianYeh}`);
    if (S.doc === d) { S.letters = r.letters; showBookTime(); }
    // (the chapters, for the time left in this one: after the book has settled, not while its first page is made)
    setTimeout(() => { if (S.doc === d) loadChapters().then(() => { if (S.doc === d) showBookTime(); }).catch(() => {}); }, 8000);
  } catch (e) { /* (no time shown) */ }
}
/** Seconds of listening for pages first..last at the reading speed set, or 0 when not known. */
function listenSeconds(first, last) {
  const L = S.letters;
  if (!L || !L.length) return 0;
  // (a scanned page is counted once it has been read here; until then, as the average of the others, or as a usual book
  // page of about 1,300 letters when none is known yet)
  const seen = S.seenLetters || {}, at = p => L[p - 1] >= 0 ? L[p - 1] : seen[p] != null ? seen[p] : -1;
  const known = L.map((_, i) => at(i + 1)).filter(x => x >= 0);
  const avg = known.length ? known.reduce((a, b) => a + b, 0) / known.length : S.doc && S.doc.hasText ? 1300 : 0;
  let n = 0;
  for (let p = Math.max(1, first); p <= Math.min(last, L.length); p++) n += at(p) >= 0 ? at(p) : avg;
  const letters = n * (translating() ? TRANSLATED_LETTERS : 1);
  return letters / (LETTERS_PER_SECOND * (Number(S.settings.speed) || 1));
}
/** Seconds of listening from where the reading is (or the page shown) to the end of page `last`. */
function secondsLeft(last) {
  const here = listenSeconds(S.page, S.page);
  const at = reader.active ? currentPiece() : null;
  const done = at && at.page === S.page && S.paras.length ? Math.min(1, Math.max(0, at.p / S.paras.length)) : 0;
  return (here * (1 - done) + (last > S.page ? listenSeconds(S.page + 1, last) : 0)) * repeatStretch();
}
/** The page the next chapter begins on, or 0 when no chapter is known after the page shown. */
function nextChapterPage() {
  if (!S.doc || bookChapters.doc !== S.doc.id) return 0;
  const later = bookChapters.list.map(c => c.page | 0).filter(n => n > S.page && n <= S.doc.pages);
  return later.length ? Math.min(...later) : 0;
}
// «حدود ۱۲ دقیقه تا پایان فصل · حدود ۳ ساعت تا پایان کتاب», in the reading bar
function showBookTime() {
  const el = $("bookTime");
  if (!el) return;
  // (the letters of a scanned page, once it has been read by OCR here)
  if (S.doc && S.letters && S.letters[S.page - 1] < 0 && S.paras.length && S.pageDone !== false && !translating()) {
    (S.seenLetters ||= {})[S.page] = S.paras.reduce((a, t) => a + (String(t).match(/[\p{L}\p{N}]/gu) || []).length, 0);
  }
  const left = S.doc && !S.doc.isTyped ? secondsLeft(S.doc.pages) : 0;
  el.hidden = !(left > 0);
  if (!(left > 0)) return;
  const ch = nextChapterPage(), chLeft = ch ? secondsLeft(ch - 1) : 0;
  const donePct = S.doc && S.doc.pages > 0 ? Math.min(100, Math.max(0, Math.round((S.page / S.doc.pages) * 100))) : 0;
  el.textContent = (donePct > 0 ? fa(donePct) + "٪ · " : "") + (chLeft > 0 ? durText(chLeft) + " تا پایان فصل · " : "") + durText(left) + " تا پایان کتاب";
  el.title = "با سرعت " + pct(S.settings.speed) + "؛ کل کتاب: " + durText(listenSeconds(1, S.doc.pages) * repeatStretch()) + " شنیدن";
  syncSleepMenu();
}
// (and the place in the book: with the window hidden the page does not turn with the voice, and what was heard meanwhile was forgotten when
// the app was then quit)
setInterval(() => { if (!reader.active || reader.paused) return; rememberPlace(); if (!document.hidden) showBookTime(); }, 20000);

/* ---------------- the sleep timer ----------------
   Reading fades out over the last 20 seconds and pauses after the time chosen, or pauses where the next chapter begins.
   On Android the reading service keeps the timer (/api/read_sleep): with the screen off this page's timers do not run. */
const SLEEP_REASON = "تایمر خواب: خواندن مکث شد.", SLEEP_FADE = 20;
const sleepTimer = { end: 0, untilPage: 0, tick: 0, fade: 1, setAt: 0 };
const nativeSleep = () => document.documentElement.classList.contains("android-reader");
function syncSleepMenu() {
  const ch = nextChapterPage();
  $("sleepChapter").hidden = !ch;
  $("sleepOff").hidden = !(sleepTimer.end || sleepTimer.untilPage);
}
function showSleep() {
  const on = !!(sleepTimer.end || sleepTimer.untilPage);
  const left = sleepTimer.end ? Math.max(0, Math.ceil((sleepTimer.end - Date.now()) / 1000)) : 0;
  const label = sleepTimer.end ? fa(Math.floor(left / 60)) + ":" + fa(String(left % 60).padStart(2, "0")) : sleepTimer.untilPage ? "پایان فصل" : "تایمر خواب";
  if ($("sleepLabel").textContent !== label) $("sleepLabel").textContent = label;
  $("sleepBtn").classList.toggle("on", on);
  $("dockMore").classList.toggle("on", on);
  if ($("dockMoreLabel").textContent !== (on ? label : "بیشتر")) { $("dockMoreLabel").textContent = on ? label : "بیشتر"; if (window.fitDock) window.fitDock(); }
  $("sleepBtn").setAttribute("aria-label", on ? (sleepTimer.end ? `تایمر خواب: ${durText(left, true)} مانده` : "تایمر خواب: تا پایان این فصل") : "تایمر خواب");
  syncSleepMenu();
}
function setSleepFade(f) {
  sleepTimer.fade = f;
  if (readGain) readGain.gain.value = guideVolume() * f;
}
// time's up, or the chapter ended: the reading pauses (and goes on from here with «ادامه»)
function sleepNow() {
  clearSleep(false);
  if (reader.active && !reader.paused && !nativeSleep()) {
    rememberPlace(); actx.suspend(); reader.paused = true;
    window.setPauseReason(SLEEP_REASON); setPlayButton();
    toast(SLEEP_REASON);
  }
  setSleepFade(1);
}
function clearSleep(tellNative = true) {
  clearInterval(sleepTimer.tick);
  Object.assign(sleepTimer, { end: 0, untilPage: 0, tick: 0 });
  setSleepFade(1);
  if (tellNative && nativeSleep()) jpost("/api/read_sleep", { seconds: 0, untilPage: 0 }).catch(() => {});
  showSleep();
}
function setSleep(choice) {
  $("sleepMenu").hidden = true; $("sleepBtn").setAttribute("aria-expanded", "false");
  clearSleep(false);
  sleepTimer.setAt = Date.now();
  if (choice === "chapter") sleepTimer.untilPage = nextChapterPage();
  else if (+choice > 0) sleepTimer.end = Date.now() + +choice * 60000;
  if (nativeSleep()) jpost("/api/read_sleep", { seconds: sleepTimer.end ? +choice * 60 : 0, untilPage: sleepTimer.untilPage }).catch(e => toast(errorText(e)));
  if (sleepTimer.end || sleepTimer.untilPage) {
    runSleepTimer();
    toast(sleepTimer.end ? `خواندن ${durText(+choice * 60, true)} دیگر آرام قطع می‌شود.` : "خواندن در پایان این فصل مکث می‌کند.");
  } else toast("تایمر خواب خاموش شد.");
  showSleep();
}
function runSleepTimer() {
  clearInterval(sleepTimer.tick);
  sleepTimer.tick = setInterval(() => {
    if (sleepTimer.end) {
      const left = (sleepTimer.end - Date.now()) / 1000;
      // (Android: the reading service fades and pauses; this only counts down)
      if (left <= 0) { if (nativeSleep()) clearSleep(false); else sleepNow(); return; }
      if (!nativeSleep()) setSleepFade(left < SLEEP_FADE ? Math.max(0.04, left / SLEEP_FADE) : 1);
    } else if (sleepTimer.untilPage && !nativeSleep() && actx && reader.active && !reader.paused) {
      // (also with the window in the background, where the frames that follow the voice do not run)
      const now = actx.currentTime, at = reader.playing.find(u => now >= u.t0 && now < u.t1);
      if (at && at.page >= sleepTimer.untilPage && at.p >= 0) return sleepNow();
    }
    showSleep();
  }, 250);
}
// what the reading service did while this page was away (Android): its timer is the one that counts
window.syncNativeSleep = pos => {
  // (not just after it was set: the service may not have it yet)
  if (!pos || !nativeSleep() || Date.now() - sleepTimer.setAt < 3000) return;
  const left = Number(pos.sleepLeft) || 0, until = pos.sleepUntilPage | 0;
  if (!left && !until && (sleepTimer.end || sleepTimer.untilPage)) clearSleep(false);
  else if (left > 0) {
    // (much more time than before, or a timer this page took for over: a shake has started it again)
    const end = Date.now() + left * 1000, again = left > 2 && end > sleepTimer.end + 5000;
    if (!sleepTimer.end && !again) return;
    sleepTimer.end = end;
    if (again) { runSleepTimer(); showSleep(); toast(`تایمر خواب از نو شروع شد: ${durText(Math.round(left), true)}.`); }
  }
};
$("sleepBtn").onclick = () => {
  const menu = $("sleepMenu");
  syncSleepMenu(); setDockPanel(false, $("dockMore"));
  menu.hidden = !menu.hidden;
  $("sleepBtn").setAttribute("aria-expanded", String(!menu.hidden));
  if (!menu.hidden) menu.querySelector("button:not([hidden])").focus({ preventScroll: true });
};
$("sleepMenu").querySelectorAll("[data-sleep]").forEach(b => { b.onclick = () => setSleep(b.dataset.sleep); });
document.addEventListener("pointerdown", e => {
  const m = $("sleepMenu");
  if (!m.hidden && !m.contains(e.target) && !e.target.closest("#sleepBtn")) { m.hidden = true; $("sleepBtn").setAttribute("aria-expanded", "false"); }
});
$("sleepMenu").addEventListener("keydown", e => {
  if (e.key !== "Escape") return;
  e.preventDefault(); e.stopPropagation();
  $("sleepMenu").hidden = true; $("sleepBtn").setAttribute("aria-expanded", "false"); $("dockMore").focus();
});

/** The save window's line: how long the sound file will be, for the pages chosen. */
function showSaveLength() {
  if (!S.doc || isDocSave()) { $("mp3Len").textContent = ""; return; }
  const scope = document.querySelector("input[name=scope]:checked").value;
  let first = S.page, last = S.page;
  if (scope === "all") { first = 1; last = S.doc.pages; }
  if (scope === "range") { first = numOf($("from").value) || 1; last = numOf($("to").value) || first; }
  const sec = listenSeconds(first, last);
  $("mp3Len").textContent = sec > 0 ? "طول فایل صدا: " + durText(sec) : "";
}

var job = null, exportStarting = false;
let pollT;
function syncExportControls() {
  const busy = exportStarting || job?.status === "running";
  $("multiVoiceField").hidden = isDocSave();
  for (const control of $("mp3").querySelectorAll('input, select, #multiVoiceGrid button, #multiVoiceDefault')) {
    control.disabled = Boolean(busy);
  }
  $("mp3Start").disabled = Boolean(busy);
  $("mp3Start").hidden = job?.status === "running";
  syncWelcomeMedia();
}
var saveKind = "mp3";  // (var: applySettings may run before this line)
const isDocSave = () => saveKind === "pdf" || saveKind === "epub";
function openSave(kind) {
  if (!S.doc) { toast("اول یک فایل را باز کنید."); return; }
  if (!exportStarting && job?.status !== "running") {
    saveKind = kind;
    $("mp3Status").hidden = true;
    $("mp3Elapsed").hidden = true;
    $("mp3Diagnostics").hidden = true;
    $("from").value = fa(S.page); $("to").value = fa(S.doc.pages);
    document.querySelector(`input[name=scope][value=${isDocSave() ? "all" : "page"}]`).checked = true;
    if ($("poetryExport")) $("poetryExport").checked = !!S.settings.poetryMode;
  }
  const pdf = saveKind === "pdf", epub = saveKind === "epub", docSave = isDocSave();
  $("mp3Cancel").textContent = docSave ? "لغو" : "توقف و نگه‌داشتن بخش آماده";
  if (job?.status !== "running") $("mp3Cancel").disabled = false;
  $("mp3Title").textContent = pdf ? "ذخیره‌ی ترجمه‌ی فارسی به صورت PDF" : epub ? "ذخیره‌ی کتاب به صورت EPUB دسترس‌پذیر" : "ذخیره به صورت فایل صدا";
  $("screenOnHint").hidden = $("coolPlaceHint").hidden = !isAndroidShell();
  $("fmtField").hidden = docSave; $("careField").hidden = docSave; $("endWordField").hidden = docSave; $("poetryField").hidden = docSave;
  syncBitrate();
  if (!docSave) showChapters();
  $("mp3Start").textContent = pdf ? "ساختن PDF" : epub ? "ساختن EPUB" : "ساختن فایل صدا";
  applySettings();
  showSaveLength();
  // (Android: the PDF/EPUB is put where the reader chooses, in the system's «ذخیره» window, not straight into Downloads)
  if (docSave) $("mp3Voice").textContent = (epub
    ? "متن تمیز و قابل تنظیم کتاب (مناسب برای صفحه‌خوان و کم‌بینایان) در فایل EPUB ذخیره می‌شود"
    : "هر صفحه روی همین دستگاه به فارسی ترجمه می‌شود (برای هر صفحه چند ثانیه تا یک دقیقه)") +
    (isAndroidShell() ? "؛ بعد پنجره‌ی «ذخیره» باز می‌شود تا جای فایل را انتخاب کنید." : " و در پوشه‌ی Downloads ذخیره می‌شود.");
  openPanel("mp3");
}
// (the quality is asked for next to the format, and only when the format is MP3; chapter marks too)
function syncBitrate() {
  const mp3 = !isDocSave() && document.querySelector("input[name=afmt]:checked").value === "mp3";
  $("bitrateField").hidden = !mp3; $("chapterField").hidden = !mp3;
}
/* The book's chapters, for marks in the MP3: the PDF's own outline when it has one, else the chapters the core finds
   in the book's printed contents («فهرست»). Found once per open book. */
const bookChapters = { doc: null, list: [], fromOutline: false };
async function loadChapters() {
  if (!S.doc || bookChapters.doc === S.doc.id) return bookChapters;
  const doc = S.doc.id;
  let list = [], fromOutline = false;
  if (S.doc.engine === "pdfjs") {
    try {
      const { bookmarks } = await pdfCall({ op: "outline", pdf: S.doc.pdf });
      const valid = (bookmarks || []).map(b => ({ level: b.level || 0, page: b.page | 0, title: String(b.title || "").trim() })).filter(c => c.page >= 1 && c.title);
      const top = valid.filter(b => b.level === 0);
      const use = top.length >= 2 ? top : valid;
      list = use.map(({ page, title }) => ({ page, title }));
      fromOutline = list.length >= 2;
    } catch (_) {}
  }
  if (!fromOutline) {
    try { list = (await jget(`/api/chapters?doc=${doc}`)).chapters || []; } catch (_) { list = []; }
  }
  if (S.doc?.id !== doc) return bookChapters;
  Object.assign(bookChapters, { doc, list, fromOutline });
  return bookChapters;
}
async function showChapters() {
  $("chapterHint").textContent = "در جست‌وجوی فصل‌های کتاب…"; $("wholeBookBtn").hidden = true;
  const { list, fromOutline } = await loadChapters();
  const n = list.filter(c => c.title !== "آغاز کتاب").length;
  $("chapterHint").textContent = n >= 2
    ? `این کتاب ${fa(n)} فصل دارد (${fromOutline ? "از نشانه‌های خود PDF" : "از فهرست کتاب"}). هر فصل در فایل یک نشانه می‌گیرد.`
    : "فهرستی برای فصل‌ها در این کتاب پیدا نشد؛ فایل بدون نشانه‌ی فصل ساخته می‌شود.";
  $("wholeBookBtn").hidden = n < 2;
}
$("wholeBookBtn").onclick = () => {
  document.querySelector("input[name=scope][value=all]").checked = true;
  document.querySelector("input[name=afmt][value=mp3]").checked = true;
  $("chapterExport").checked = true;
  syncBitrate(); showSaveLength();
  $("mp3Start").focus();
};
document.querySelectorAll("input[name=afmt]").forEach(r => r.addEventListener("change", syncBitrate));
$("mp3Btn").onclick = () => openSave("mp3");
$("pdfBtn").onclick = () => openSave("pdf");
if ($("epubBtn")) $("epubBtn").onclick = () => openSave("epub");
for (const id of ["pageInput", "from", "to"]) $(id).addEventListener("input", e => { const t = fa(latinDigits(e.target.value).replace(/\D/g, "")); if (t !== e.target.value) e.target.value = t; });
$("from").oninput = $("to").oninput = () => { document.querySelector('input[name=scope][value=range]').checked = true; showSaveLength(); };
document.querySelectorAll("input[name=scope]").forEach(r => r.addEventListener("change", showSaveLength));
$("mp3Start").onclick = async () => {
  if (exportStarting || job?.status === "running") return;
  // reading is stopped, not paused: a paused reader goes on preparing speech and slows the file. The place is kept for «خواندن».
  if (reader.active) {
    const at = currentPiece();
    resumeAt = at && { doc: S.doc.id, page: at.page, p: at.p, start: at.start || 0 };
    stopReading(false);
    toast("خواندن متوقف شد تا فایل زودتر ساخته شود؛ دکمه‌ی خواندن از همان‌جا ادامه می‌دهد.");
  }
  const scope = document.querySelector("input[name=scope]:checked").value, doc = S.doc;
  if (!doc) return;
  let first = S.page, last = S.page;
  if (scope === "all") { first = 1; last = doc.pages; }
  if (scope === "range") { first = numOf($("from").value); last = numOf($("to").value); }
  // (1.29 deep check: an empty or reversed range is put right instead of being sent as it is)
  if (!(first >= 1)) first = 1;
  if (!(last >= 1)) last = first;
  if (last < first) [first, last] = [last, first];
  first = Math.min(first, doc.pages); last = Math.min(last, doc.pages);
  exportStarting = true;
  syncExportControls();
  try {
    if (doc.engine === "pdfjs") {
      // Stream scanned pages just ahead of export instead of OCRing the entire book before starting.
      let scansOnly = null;
      try {
        const lens = await jget(`/api/lengths?doc=${doc.id}&scans=1`);
        if (lens && Array.isArray(lens.letters)) scansOnly = lens.letters;
      } catch (_) {}
      exportPrep = { docId: doc.id, scans: scansOnly, sent: new Set(), busy: false };
      let seeded = 0;
      for (let n = first; n <= last && seeded < 2; n++) {
        if (!scansOnly || scansOnly[n - 1] < 0) {
          $("mp3Status").hidden = false;
          $("mp3Text").textContent = `آماده کردن صفحه‌ی ${fa(n)}…`;
          await givePicture(n, doc.id);
          exportPrep.sent.add(n);
          seeded++;
        }
      }
    }
    if (S.doc !== doc) { $("mp3Status").hidden = true; return; }  // (the book was shut before its file was begun)
    job = saveKind === "pdf" ? await jpost("/api/pdf", { doc: doc.id, first, last })
      : saveKind === "epub" ? await jpost("/api/epub", { doc: doc.id, first, last, reversed: S.settings.reversed, persianYeh: S.settings.persianYeh, translate: translating() })
      : await jpost("/api/mp3", { doc: doc.id, first, last, voice: S.settings.voice,
      voices: $("multiVoiceExport").checked ? exportVoiceIds() : [], cast: $("castExport").checked,
      speed: S.settings.speed,
      format: document.querySelector("input[name=afmt]:checked").value,
      endWord: $("endWordExport").checked, poetry: $("poetryExport").checked,
      chapterMarks: $("chapterExport").checked, chapters: bookChapters.doc === doc.id && bookChapters.fromOutline ? bookChapters.list : [],
      bitrate: S.settings.bitrate, reversed: S.settings.reversed, persianYeh: S.settings.persianYeh, translate: translating() });
    $("mp3Status").hidden = false; $("mp3Reveal").hidden = true;
    $("mp3Pct").textContent = fa(0) + "%"; $("mp3Eta").textContent = "";
    // (a stop pressed on the last export left the button disabled: the new export would show "stopping" for ever)
    $("mp3Start").disabled = true; $("mp3Cancel").disabled = false; $("mp3Cancel").hidden = false;
    poll();
  } catch (e) { toast(errorText(e)); } finally {
    exportStarting = false;
    syncExportControls();
  }
};
$("mp3Reveal").onclick = () => {
  // (where sound files stay inside the app: its own list is shown)
  if (S.library && !isDocSave()) { $("mp3").hidden = true; openPanel("libPanel"); return libShow(); }
  if (job) jpost("/api/reveal?id=" + job.id, {}).catch(e => toast(errorText(e)));
};
$("mp3Cancel").onclick = async () => {
  if (!job || job.status !== "running") return;
  $("mp3Cancel").disabled = true;
  $("mp3Text").textContent = "در حال توقف و ذخیره‌ی بخش آماده…";
  try { await jpost("/api/cancel?id=" + job.id, {}); }
  catch (e) { $("mp3Cancel").disabled = false; toast(errorText(e)); }
};
// A file is still being made but this page is new (the system closed the old page to free memory, or the page was
// opened again): show the work's progress again instead of the start page. The work itself never stopped.
function resumeExport(j) {
  job = j;
  saveKind = j.kind === "pdf" ? "pdf" : j.kind === "epub" ? "epub" : "mp3";
  jobClock = { id: j.id, t0: Date.now() - (Number(j.elapsedSeconds) || 0) * 1000 };
  const pdf = saveKind === "pdf", epub = saveKind === "epub", docSave = isDocSave();
  $("mp3Title").textContent = pdf ? "ذخیره‌ی ترجمه‌ی فارسی به صورت PDF" : epub ? "ذخیره‌ی کتاب به صورت EPUB دسترس‌پذیر" : "ذخیره به صورت فایل صدا";
  $("mp3Cancel").textContent = docSave ? "لغو" : "توقف و نگه‌داشتن بخش آماده";
  $("mp3Cancel").disabled = false; $("mp3Cancel").hidden = false;
  $("mp3Status").hidden = false; $("mp3Reveal").hidden = true;
  $("fmtField").hidden = docSave; $("careField").hidden = docSave; $("endWordField").hidden = docSave; $("poetryField").hidden = docSave;
  syncExportControls();
  openPanel("mp3");
  // (the progress sits below the settings, which are only shown greyed: bring it into view)
  setTimeout(() => $("mp3Status").scrollIntoView({ block: "center" }), 150);
  poll();
}
// how long is left, from how fast the work has gone so far: «حدود ۵ دقیقه مانده · حدود ساعت ۲۱:۴۵ آماده است»
let jobClock = { id: null, t0: 0 };
function timeLeft(progress) {
  const spent = job.elapsedSeconds ?? (Date.now() - jobClock.t0) / 1000;
  if (!(progress >= 0.02) || spent < 8) return "در حال برآورد زمان…";
  // Track recent progress samples so ETA adapts accurately if the device warms up and slows down.
  if (!jobClock.hist) jobClock.hist = [];
  const last = jobClock.hist[jobClock.hist.length - 1];
  if (!last || spent - last.t >= 15) {
    jobClock.hist.push({ t: spent, p: progress });
    while (jobClock.hist.length > 2 && spent - jobClock.hist[0].t > 180) jobClock.hist.shift();
  }
  let rate = progress / spent;
  const old = jobClock.hist[0];
  if (old && spent - old.t >= 45 && progress - old.p > 0.002) {
    const recentRate = (progress - old.p) / (spent - old.t);
    rate = 0.7 * recentRate + 0.3 * rate;
  }
  const left = (1 - progress) / Math.max(rate, 1e-9);
  const ready = new Date(Date.now() + left * 1000);
  const clock = fa(ready.getHours()) + ":" + fa(String(ready.getMinutes()).padStart(2, "0"));
  const h = Math.floor(left / 3600), m = Math.round((left % 3600) / 60);
  const span = left < 50 ? "کمتر از یک دقیقه" : h ? `حدود ${fa(h)} ساعت${m ? " و " + fa(m) + " دقیقه" : ""}` : `حدود ${fa(Math.max(1, m))} دقیقه`;
  return `${span} مانده · حدود ساعت ${clock} آماده است`;
}
let exportPrep = { docId: null, scans: null, sent: new Set(), busy: false };
async function pumpExportPictures(j) {
  if (!j || j.status !== "running" || !S.doc || S.doc.engine !== "pdfjs" || S.doc.id !== j.docId || exportPrep.busy) return;
  exportPrep.busy = true;
  try {
    if (exportPrep.docId !== j.docId) {
      let scans = null;
      try {
        const lens = await jget(`/api/lengths?doc=${j.docId}&scans=1`);
        if (lens && Array.isArray(lens.letters)) scans = lens.letters;
      } catch (_) {}
      exportPrep = { docId: j.docId, scans, sent: new Set(), busy: true };
    }
    const cur = Math.max(j.firstPage || 1, j.currentPage || j.firstPage || 1);
    const end = Math.min(j.lastPage || S.doc.pages, cur + 3);
    for (let n = cur; n <= end; n++) {
      if (!job || job.id !== j.id || job.status !== "running" || !S.doc || S.doc.id !== j.docId) break;
      if (exportPrep.sent.has(n)) continue;
      if (exportPrep.scans && exportPrep.scans[n - 1] >= 0) continue;
      await givePicture(n, j.docId);
      exportPrep.sent.add(n);
    }
  } catch (_) {} finally {
    exportPrep.busy = false;
  }
}
async function poll() {
  clearTimeout(pollT);
  try { job = await jget("/api/job?id=" + job.id); } catch (e) { pollT = setTimeout(poll, 2000); return; }
  if (jobClock.id !== job.id) jobClock = { id: job.id, t0: Date.now() };
  const pct = Math.min(100, Math.max(0, Math.round((Number(job.progress) || 0) * 100)));
  $("mp3Bar").style.width = (job.status === "done" ? 100 : pct) + "%";
  $("mp3Prog").setAttribute("aria-valuenow", job.status === "done" ? 100 : pct);
  const len = durText(job.seconds, true);
  const pdf = saveKind === "pdf", epub = saveKind === "epub", docSave = isDocSave();
  const elapsed = $("mp3Elapsed");
  elapsed.hidden = job.status !== "running" || !Number.isFinite(job.elapsedSeconds);
  if (!elapsed.hidden) elapsed.textContent = `زمان سپری‌شده: ${durText(job.elapsedSeconds, true)}`;
  const diagnostics = $("mp3Diagnostics");
  if (!docSave && job.progress >= 0.01 && Array.isArray(job.profile)) {
    diagnostics.hidden = false;
    diagnostics.textContent = takeDiagText(job.profile, job.reasons, job.elapsedSeconds);
  } else diagnostics.hidden = true;
  if (job.status === "running") {
    pumpExportPictures(job);
    if ($("mp3Cancel").disabled) {
      $("mp3Text").textContent = "در حال توقف و ذخیره‌ی بخش آماده…";
      pollT = setTimeout(poll, 700); return;
    }
    // (the sign at the number's right, close to it: «۳۵%», whatever the direction of the line around it)
    $("mp3Pct").textContent = fa(pct) + "%";
    $("mp3Eta").textContent = job.lowBattery ? "" : timeLeft(job.progress);
    $("mp3Text").classList.toggle("hot", job.heat >= 2 || !!job.lowBattery);
    $("mp3Text").textContent = job.lowBattery ? "باتری کم است (۲۰٪ یا کمتر). کار متوقف شده است و با وصل کردن شارژر خودش ادامه پیدا می‌کند." : job.heat >= 2 ? (job.heat >= 3 ? "دستگاه خیلی داغ شده است. کار تا خنک شدن آن متوقف شده است و بعد خودش ادامه پیدا می‌کند." : "دستگاه داغ شده است. برای سلامت آن، کار آهسته‌تر پیش می‌رود.") : docSave ? (epub ? "در حال ساختن فایل EPUB…" : "در حال ترجمه…") : (pct === 0 ? (S.doc?.scanned && job.currentPage >= 1 ? `در حال خواندن و آماده کردن بخش نخست (صفحه‌ی ${fa(job.currentPage)})…` : "در حال آماده کردن نخستین بخش… (ممکن است چند ثانیه تا چند دقیقه طول بکشد)") : `در حال ساختن… تا اینجا ${len} صدا`);
    pollT = setTimeout(poll, 700); return;
  }
  syncExportControls();
  $("mp3Cancel").hidden = true;
  $("mp3Eta").textContent = "";
  $("mp3Text").classList.remove("hot");
  $("mp3Pct").textContent = job.status === "done" ? fa(100) + "%" : (pct > 0 ? fa(pct) + "%" : "");
  if (job.status === "done") {
    $("mp3Text").textContent = (S.library && !docSave ? `فایل ساخته شد و در «فایل‌های من» است: «${job.saved}»` : isAndroidShell() ? `فایل آماده شد: «${job.saved}». جایش را در پنجره‌ی «ذخیره» انتخاب کنید.` : `فایل در پوشه‌ی دانلودها ذخیره شد: «${job.saved}»`) + (docSave ? "" : ` · ${len}`);
    $("mp3Reveal").hidden = false;
  } else if (job.status === "cancelled") {
    $("mp3Text").textContent = job.saved ? `متوقف شد. صدای آماده‌شده به‌صورت فایل ناقص نگه داشته شد: «${job.saved}» · ${len}` : "متوقف شد؛ هنوز بخشی از صدا آماده نشده بود.";
    $("mp3Reveal").hidden = !job.saved;
  }
  else $("mp3Text").textContent = "ساخته نشد: " + errorText(job.error || "خطای نامشخص");
}

/* ---------------- «فایل‌های من»: iOS-style private audio library & Now Playing card ---------------- */
// the listening speed of saved files: kept on this device, the same for every file; pitch stays as it is
const LIB_SPEEDS = [0.75, 1, 1.25, 1.5, 1.75, 2];
let libSpeed = 1;
try { const v = Number(localStorage.getItem("khana-lib-speed")); if (LIB_SPEEDS.includes(v)) libSpeed = v; } catch (e) {}
let libUrl = null, libT = 0, libSeekBusy = false, libDurationMs = 0, libPositionMs = 0, libPaused = false, libActiveName = "";
const isAndroidShell = () => document.documentElement.classList.contains("android-reader");
const LIB_PLAY_SVG = '<svg class="ic-play-creative" viewBox="0 0 32 32" aria-hidden="true" focusable="false">' +
  '<circle cx="16" cy="16" r="13.5" fill="currentColor" fill-opacity=".11"/>' +
  '<path d="M23.2 11.4a8.6 8.6 0 0 1 0 9.2" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" opacity=".55"/>' +
  '<path d="M12.3 10.2c0-1.05 1.16-1.68 2.04-1.12l9.1 5.8c.82.52.82 1.72 0 2.24l-9.1 5.8c-.88.56-2.04-.07-2.04-1.12V10.2Z" fill="currentColor"/>' +
  '</svg>';
const LIB_PAUSE_SVG = '<svg class="ic-pause-creative" viewBox="0 0 32 32" aria-hidden="true" focusable="false">' +
  '<circle cx="16" cy="16" r="13.5" fill="currentColor" fill-opacity=".16"/>' +
  '<rect x="10.8" y="9.8" width="3.8" height="12.4" rx="1.6" fill="currentColor"/>' +
  '<rect x="17.4" y="9.8" width="3.8" height="12.4" rx="1.6" fill="currentColor"/>' +
  '</svg>';
const LIB_SHARE_SVG = '<svg viewBox="0 0 24 24" aria-hidden="true" focusable="false"><g fill="none" stroke="currentColor" stroke-width="1.95" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3.5v11.5m-4-4 4 4 4-4"/><path d="M5 15.5v3A1.75 1.75 0 0 0 6.75 20.25h10.5A1.75 1.75 0 0 0 19 18.5v-3"/></g></svg>';
const LIB_TRASH_SVG = '<svg viewBox="0 0 24 24" aria-hidden="true" focusable="false"><g fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M4.5 7h15M9.5 4.2h5M7 7l.75 11.8A1.8 1.8 0 0 0 9.55 20.5h4.9a1.8 1.8 0 0 0 1.8-1.7L17 7"/><path d="M10.3 11v5.2M13.7 11v5.2"/></g></svg>';

function libClock(ms) {
  const s = Math.max(0, Math.floor((ms || 0) / 1000));
  const h = Math.floor(s / 3600), m = Math.floor((s % 3600) / 60), sec = s % 60;
  const mm = String(m).padStart(2, "0"), ss = String(sec).padStart(2, "0");
  return (h > 0 ? String(h).padStart(2, "0") + ":" : "") + mm + ":" + ss;
}
function libCleanTitle(name) {
  return String(name || "").replace(/\.(mp3|wav|m4a)$/i, "");
}
function libExtBadge(name) {
  const m = /\.(mp3|wav|m4a)$/i.exec(String(name || ""));
  return m ? m[1].toUpperCase() : "AUDIO";
}
function syncLibRows() {
  document.querySelectorAll("#libList .librow").forEach(row => {
    const isCur = !!libActiveName && row.dataset.name === libActiveName;
    const isPlaying = isCur && !libPaused;
    row.classList.toggle("is-active", isCur);
    row.classList.toggle("is-playing", isPlaying);
    const btn = row.querySelector(".lib-play-btn");
    if (btn) {
      btn.innerHTML = isPlaying ? LIB_PAUSE_SVG : LIB_PLAY_SVG;
      btn.setAttribute("aria-label", (isPlaying ? "مکث " : isCur ? "ادامه‌ی پخش " : "پخش ") + libCleanTitle(row.dataset.name));
      btn.title = isPlaying ? "مکث" : (isCur ? "ادامه" : "پخش");
    }
  });
}
function renderLibNowPlaying(name, posMs, durMs, paused) {
  libActiveName = name || "";
  libPaused = !!paused;
  libPositionMs = Math.max(0, posMs || 0);
  libDurationMs = Math.max(0, durMs || 0);
  const card = $("libPlayer");
  if (!libActiveName) {
    card.hidden = true;
    card.classList.remove("is-playing");
    syncLibRows();
    return;
  }
  card.hidden = false;
  card.classList.toggle("is-playing", !libPaused);
  $("libNow").textContent = libCleanTitle(libActiveName);
  if ($("libNowSub")) $("libNowSub").textContent = (libPaused ? "متوقف‌شده · " : "در حال پخش · ") + libExtBadge(libActiveName) + (libSpeed !== 1 ? " · " + fa(String(libSpeed)) + "×" : "");
  if ($("libBgHint")) $("libBgHint").hidden = !isAndroidShell();
  const pp = $("libPlayPause");
  if (pp) {
    const icPlay = pp.querySelector(".ic-play"), icPause = pp.querySelector(".ic-pause");
    // (an <svg> has no .hidden property: the attribute itself is set)
    if (icPlay && icPause) { icPlay.toggleAttribute("hidden", !libPaused); icPause.toggleAttribute("hidden", libPaused); }
    pp.setAttribute("aria-label", libPaused ? "ادامه‌ی پخش" : "مکث پخش");
  }
  const seek = $("libSeek");
  if (seek && !libSeekBusy) {
    const val = libDurationMs > 0 ? Math.min(1000, Math.max(0, Math.round((libPositionMs * 1000) / libDurationMs))) : 0;
    seek.value = val;
    seek.style.setProperty("--seek-pct", (val / 10) + "%");
  }
  // what is left, at the chosen speed
  const remMs = Math.max(0, libDurationMs - libPositionMs) / libSpeed;
  if ($("libElapsed")) $("libElapsed").textContent = libClock(libPositionMs);
  if ($("libRemaining")) $("libRemaining").textContent = libDurationMs > 0 ? "−" + libClock(remMs) : "00:00";
  if ($("libTime")) $("libTime").textContent = `${libClock(libPositionMs)} / ${libClock(libDurationMs)}`;
  syncLibSpeed();
  syncLibRows();
}
function syncLibSpeed() {
  document.querySelectorAll("#libSpeedChips button").forEach(b => {
    const on = Number(b.dataset.speed) === libSpeed;
    b.classList.toggle("on", on);
    b.setAttribute("aria-pressed", on ? "true" : "false");
  });
  const i = LIB_SPEEDS.indexOf(libSpeed);
  const chips = $("libSpeedChips");
  if (chips) chips.style.setProperty("--speed-i", String(Math.max(0, i)));
}
async function libSetSpeed(v) {
  if (!LIB_SPEEDS.includes(v)) return;
  libSpeed = v;
  try { localStorage.setItem("khana-lib-speed", String(v)); } catch (e) {}
  const au = $("libAudio");
  if (au) { au.preservesPitch = true; au.defaultPlaybackRate = v; au.playbackRate = v; }
  renderLibNowPlaying(libActiveName, libPositionMs, libDurationMs, libPaused);
  if (isAndroidShell() && libActiveName) await jpost("/api/lib_play_speed", { speed: v });
}
document.querySelectorAll("#libSpeedChips button").forEach(b => {
  b.setAttribute("aria-label", "سرعت " + b.querySelector(".n").textContent + " برابر");
  b.onclick = () => libSetSpeed(Number(b.dataset.speed)).catch(e => toast(errorText(e)));
});
syncLibSpeed();
function libStop(keepNative = false) {
  clearTimeout(libT); libT = 0;
  const au = $("libAudio");
  au.pause(); au.removeAttribute("src"); au.load();
  if (libUrl) { URL.revokeObjectURL(libUrl); libUrl = null; }
  if (!keepNative && isAndroidShell()) {
    jpost("/api/lib_play_stop", {}).catch(() => {});
  }
  if (!keepNative) renderLibNowPlaying("", 0, 0, true);
}
let libPendingUntil = 0;
async function libPoll() {
  clearTimeout(libT);
  if ($("libPanel").hidden || !isAndroidShell()) return;
  try {
    const st = await jget("/api/lib_play_status");
    if (!st.active) {
      // Android starts the foreground playback service asynchronously. Keep
      // the selected file visible while that service is coming up.
      if (libActiveName && Date.now() < libPendingUntil) {
        libT = setTimeout(libPoll, 350);
        return;
      }
      renderLibNowPlaying("", 0, 0, true);
      if (st.error) toast(st.error);
      return;
    }
    libPendingUntil = 0;
    renderLibNowPlaying(st.name || "", st.positionMs || 0, st.durationMs || 0, !!st.paused);
    libT = setTimeout(libPoll, 400);
  } catch (e) {
    if (libActiveName && Date.now() < libPendingUntil) libT = setTimeout(libPoll, 500);
  }
}
async function libTogglePlayPause() {
  if (!libActiveName) return;
  if (isAndroidShell()) {
    const nextPaused = !libPaused;
    renderLibNowPlaying(libActiveName, libPositionMs, libDurationMs, nextPaused);
    await jpost("/api/lib_play_pause", { paused: nextPaused });
    libPoll();
  } else {
    const au = $("libAudio");
    if (au.paused) await playSound(au);
    else au.pause();
  }
}
async function libSeekToMs(targetMs) {
  const clamped = libDurationMs > 0 ? Math.max(0, Math.min(libDurationMs, Math.round(targetMs))) : Math.max(0, Math.round(targetMs));
  if (isAndroidShell()) {
    await jpost("/api/lib_play_seek", { positionMs: clamped });
    libPoll();
  } else {
    const au = $("libAudio");
    if (Number.isFinite(au.duration)) au.currentTime = clamped / 1000;
    renderLibNowPlaying(libActiveName, clamped, libDurationMs, au.paused);
  }
}
(function bindLibAudioEvents() {
  const au = $("libAudio");
  if (!au) return;
  const syncAu = () => {
    if (isAndroidShell() || !libActiveName) return;
    const dur = Number.isFinite(au.duration) ? Math.round(au.duration * 1000) : libDurationMs;
    const pos = Math.round((au.currentTime || 0) * 1000);
    renderLibNowPlaying(libActiveName, pos, dur, au.paused);
  };
  au.addEventListener("loadedmetadata", syncAu);
  au.addEventListener("timeupdate", syncAu);
  au.addEventListener("play", syncAu);
  au.addEventListener("pause", syncAu);
  au.addEventListener("ended", () => { if (!isAndroidShell()) renderLibNowPlaying(libActiveName, 0, libDurationMs, true); });
})();
if ($("libPlayPause")) $("libPlayPause").onclick = () => {
  libTogglePlayPause().catch(e => toast(errorText(e)));
};
if ($("libBack15")) $("libBack15").onclick = () => {
  libSeekToMs(libPositionMs - 15000).catch(e => toast(errorText(e)));
};
if ($("libFwd15")) $("libFwd15").onclick = () => {
  libSeekToMs(libPositionMs + 15000).catch(e => toast(errorText(e)));
};
if ($("libStopBtn")) $("libStopBtn").onclick = () => libStop(false);
if ($("libSeek")) {
  $("libSeek").oninput = () => {
    libSeekBusy = true;
    const val = Number($("libSeek").value) || 0;
    $("libSeek").style.setProperty("--seek-pct", (val / 10) + "%");
    const ms = libDurationMs > 0 ? Math.round((val / 1000) * libDurationMs) : 0;
    if ($("libElapsed")) $("libElapsed").textContent = libClock(ms);
    if ($("libRemaining")) $("libRemaining").textContent = libDurationMs > 0 ? "−" + libClock(Math.max(0, libDurationMs - ms)) : "00:00";
    if ($("libTime")) $("libTime").textContent = `${libClock(ms)} / ${libClock(libDurationMs)}`;
  };
  $("libSeek").onchange = () => {
    const val = Number($("libSeek").value) || 0;
    const ms = libDurationMs > 0 ? Math.round((val / 1000) * libDurationMs) : 0;
    libSeekBusy = false;
    libSeekToMs(ms).catch(e => toast(errorText(e)));
  };
}
async function libShow() {
  let r;
  try { r = await jget("/api/library"); } catch (e) { return toast(errorText(e)); }
  const list = $("libList");
  list.textContent = "";
  $("libEmpty").hidden = r.files.length > 0;
  // (the only thing Khana keeps that grows with use: the saved sound files. Their total is shown, and above 1 GB a reminder to
  // delete the ones already heard; nothing is deleted on its own, they are the reader's files)
  const total = r.files.reduce((n, f) => n + (f.bytes || 0), 0), mb = total / 1048576;
  $("libTotal").hidden = !r.files.length;
  $("libTotal").textContent = fa(r.files.length) + " فایل صوتی · " + (mb >= 1024 ? fa((mb / 1024).toFixed(1)) + " گیگابایت" : fa(Math.max(1, Math.round(mb))) + " مگابایت") + " در حافظه‌ی خصوصی برنامه"
    + (mb >= 1024 ? " — فایل‌های شنیده‌شده را در صورت نیاز پاک کنید." : "");
  for (const f of r.files) {
    const row = document.createElement("div");
    row.className = "librow";
    row.dataset.name = f.name;

    const play = document.createElement("button");
    play.type = "button";
    play.className = "lib-play-btn";
    play.innerHTML = LIB_PLAY_SVG;
    play.setAttribute("aria-label", "پخش " + libCleanTitle(f.name));

    const info = document.createElement("div");
    info.className = "lib-info";
    const titleRow = document.createElement("div");
    titleRow.className = "lib-title-row";
    const name = document.createElement("bdi");
    name.className = "name";
    name.dir = "auto";
    name.textContent = libCleanTitle(f.name);
    const badge = document.createElement("span");
    badge.className = "lib-fmt-badge";
    badge.dir = "ltr";
    badge.textContent = libExtBadge(f.name);
    const wave = document.createElement("span");
    wave.className = "lib-live-wave";
    wave.setAttribute("aria-hidden", "true");
    wave.innerHTML = "<i></i><i></i><i></i>";
    titleRow.append(name, badge, wave);

    const size = document.createElement("span");
    size.className = "size";
    const sizeText = f.bytes >= 1048576 ? fa((f.bytes / 1048576).toFixed(1)) + " مگابایت" : fa(Math.max(1, Math.round(f.bytes / 1024))) + " کیلوبایت";
    let dateText = "";
    if (f.created > 0) {
      try { dateText = new Intl.DateTimeFormat("fa-IR", { dateStyle: "medium", timeStyle: "short" }).format(new Date(f.created * 1000)); } catch (_) {}
    }
    // (each piece kept on one line: the time does not wrap away from its date)
    [f.seconds > 0 ? durText(f.seconds, true) : "", sizeText, dateText].filter(Boolean).forEach((t, i) => {
      if (i) size.append("  ·  ");
      const part = document.createElement("span");
      part.textContent = t;
      size.append(part);
    });
    info.append(titleRow, size);

    const q = "name=" + encodeURIComponent(f.name);
    const startOrToggle = async () => {
      if (libActiveName === f.name) {
        try { await libTogglePlayPause(); } catch (e) { toast(errorText(e)); }
        return;
      }
      stopReading();
      const wanted = askedSound($("libPanel"));
      try {
        libStop(true);
        play.disabled = true;
        if (isAndroidShell()) {
          libPendingUntil = Date.now() + 8000;
          renderLibNowPlaying(f.name, 0, Math.round((f.seconds || 0) * 1000), false);
          await jpost("/api/lib_play_start", { name: f.name, speed: libSpeed });
          libPoll();
        } else {
          const blob = await (await api("/api/library_file?" + q)).blob();
          if (!wanted()) return;
          libUrl = URL.createObjectURL(blob);
          const au = $("libAudio");
          au.src = libUrl;
          au.preservesPitch = true;
          au.defaultPlaybackRate = libSpeed;
          au.playbackRate = libSpeed;
          renderLibNowPlaying(f.name, 0, Math.round((f.seconds || 0) * 1000), false);
          await playSound(au);
        }
      } catch (e) { if (libUrl) { URL.revokeObjectURL(libUrl); libUrl = null; } if (!wanted()) return; libPendingUntil = 0; renderLibNowPlaying("", 0, 0, true); toast(errorText(e)); } finally { play.disabled = false; }
    };
    play.onclick = startOrToggle;
    info.onclick = startOrToggle;

    const acts = document.createElement("div");
    acts.className = "acts";
    const out = document.createElement("button");
    out.type = "button";
    out.className = "lib-act-btn lib-save-btn";
    out.innerHTML = LIB_SHARE_SVG + '<span class="lib-act-lbl">ذخیره</span>';
    out.title = "ذخیره در دستگاه";
    out.setAttribute("aria-label", "ذخیره در دستگاه: " + libCleanTitle(f.name));
    out.onclick = e => {
      e.stopPropagation();
      jpost("/api/library_export?" + q, {}).catch(err => toast(errorText(err)));
    };

    const del = document.createElement("button");
    del.type = "button";
    del.className = "lib-act-btn lib-del-btn";
    del.innerHTML = LIB_TRASH_SVG;
    del.title = "حذف فایل";
    del.setAttribute("aria-label", "حذف " + libCleanTitle(f.name));
    del.onclick = async e => {
      e.stopPropagation();
      if (!await askConfirm(`«${libCleanTitle(f.name)}» حذف شود؟`)) return;
      try {
        if (libActiveName === f.name) libStop(false);
        await jpost("/api/library_delete?" + q, {});
        toast("حذف شد.");
        libShow();
      } catch (err) { toast(errorText(err)); }
    };
    acts.append(out, del);
    row.append(play, info, acts);
    list.append(row);
  }
  syncLibRows();
  if (isAndroidShell()) libPoll();
}
$("libBtn").onclick = () => { openPanel("libPanel"); libShow(); };
new MutationObserver(() => {
  if ($("libPanel").hidden) {
    if (isAndroidShell()) clearTimeout(libT);
    else libStop(false);
  }
}).observe($("libPanel"), { attributes: true, attributeFilter: ["hidden"] });

/* ---------------- misc ---------------- */
let toastT;
// (1.29) a message stays long enough to be read slowly or through a magnifier: at least 6 seconds and longer for a longer message,
// twice as long with «نمایش درشت و پررنگ»; a touch closes it sooner (it used to vanish after 3.5 seconds, however long it was)
/** An error, in words for the reader. The app's own messages are Persian; one of the browser's own («null is not an object…»)
    tells a reader nothing, and a screen reader spells it out: it goes to the log, and a plain sentence is shown. */
function errorText(e, otherwise = "این کار انجام نشد. دوباره امتحان کنید.") {
  const said = String(e && e.message || "");
  if (/[\u0621-\u06CC]/.test(said)) return said;
  return otherwise;
}
function toast(msg, onTap = null) {
  sayUi(String(msg), { after: true });
  const t = $("toast");
  t.textContent = msg;
  t.dataset.at = performance.now();
  t.classList.toggle("clickable", typeof onTap === "function");
  t.hidden = false; t.scrollTop = 0;
  clearTimeout(toastT);
  const ms = Math.max(6000, 2500 + String(msg).length * 70) * (S.settings && S.settings.lowVision ? 2 : 1);
  t.onclick = () => {
    clearTimeout(toastT);
    t.hidden = true;
    t.classList.remove("clickable");
    if (typeof onTap === "function") onTap();
  };
  toastT = setTimeout(() => { t.hidden = true; t.classList.remove("clickable"); }, ms);
}
let resizeT; addEventListener("resize", () => { clearTimeout(resizeT); resizeT = setTimeout(() => S.doc && S.view === "page" && renderPageImage(), 250); });

async function init() {
  try {
    // (the app lock, web/lock.js: if the app is locked the start waits here for the password)
    if (window.khanaLockGate) await window.khanaLockGate();
    const r = await jget("/api/init");
    S.settings = r.settings; S.voices = r.voices;
    // Replace the dated glossy icon treatment with the new iOS/macOS-style line icons.
    if (S.settings.iconStyle === "glossy") {
      S.settings.iconStyle = "ios";
      jpost("/api/settings", S.settings).catch(() => {});
    }
    S.library = !!r.library; $("libBtn").hidden = !S.library;
    $("aboutVersion").textContent = r.version || "";
    $("trQualityBox").hidden = !!r.oneQuality;
    $("keepRecentBox").checked = S.settings.recentCopies === true;
    // (off: no copy of any book stays in the app)
    if (S.settings.recentCopies !== true) {
      jpost("/api/recent_keep", { keep: [] }).catch(() => {});
      if (Object.keys(S.settings.recent || {}).length) { S.settings.recent = {}; keepSettings(); }
    }
    showRecent();
    // (editing by voice needs the recognizer, which the Mac and Android apps have, and the microphone)
    $("voiceBtn").hidden = !(r.canListen && navigator.mediaDevices && !window.KHANA_NO_MIC);
    if ($("pronMic")) $("pronMic").hidden = !(r.canListen && navigator.mediaDevices && !window.KHANA_NO_MIC);
    // (speech to text: the Mac app carries the model; a live recording also needs the microphone)
    $("sttRow").hidden = !r.canWrite;
    $("sttLive").hidden = !(navigator.mediaDevices && !window.KHANA_NO_MIC);
    $("voiceMeterBtn").hidden = !(navigator.mediaDevices && !window.KHANA_NO_MIC);
    pr.can = !!(r.canListen && navigator.mediaDevices && !window.KHANA_NO_MIC);
    $("dafBtn").hidden = !(navigator.mediaDevices && !window.KHANA_NO_MIC);
    applyGuideVolume();
    fillVoices(r.voices);
    applySettings(); renderLexicon(); syncChrome(); setPlayButton();
    if (r.job?.status === "running") resumeExport(r.job);
    else if (S.settings.startSound !== false) startChime();
    offerSpokenButtons();
    opened.started = true;
    takeOpened();
  } catch (e) { const why = "برنامه درست اجرا نشد: " + errorText(e, "آن را ببندید و دوباره باز کنید."); note(why, true); toast(why); }
}
// (after every script has run: web/lock.js comes after this one)
if (document.readyState === "loading") addEventListener("DOMContentLoaded", init); else init();


/* ---------------- editing the text: a paragraph changed or taken out, a word changed everywhere ---------------- */
// The corrections are kept on this computer, per book, and reach the reading, the MP3 and the PDF.
const editQuery = () => `doc=${S.doc.id}&rev=${!!S.settings.reversed}&yeh=${!!S.settings.persianYeh}&tr=${translating()}`;
let editGen = 0, lastFound = null, lastSave = null;
async function sendEdit(body, keep) {
  if (!S.doc) return false;
  const doc = S.doc.id, page = S.page, query = editQuery();
  try {
    const r = await (lastSave = jpost(`/api/edit?${query}`, { n: page, ...body }));
    if (r.error) { toast(r.error); return false; }
    if (!S.doc || S.doc.id !== doc) return false;
    editGen++;
    if (body.kind === "word" && typeof r.found === "number") {
      lastFound = r.found;
      toast(r.found ? `در ${fa(r.found)} جای کتاب عوض شد.` : "کلمه پیدا نشد. املای آن را بررسی کنید.");
    }
    // (1.29 deep check: the page shown now, which may be a later one if «بعدی» was pressed while this edit was saved)
    const y = window.scrollY, here = S.page;
    lexGen++; clearTtsCache(); bufCache.clear(); dropOldSpeech();
    pageCache.clear(); stopReading();
    await loadPage(here);
    if (!S.doc || S.doc.id !== doc) return false;
    if (here === page) window.scrollTo(0, y);
    $("edInfo").textContent = r.edits ? `${fa(r.edits)} ویرایش در این کتاب` : "";
    $("edUndo").disabled = !r.canUndo;
    return true;
  } catch (e) { toast(errorText(e)); return false; }
}
// Before another book takes this one's place: the paragraph being edited is saved, and the save is waited for.
// (A press of «باز کردن» leaves the paragraph, which saves it; a file dropped on the window, or one from another app, does not.)
async function leaveParagraph() {
  saveParagraph(document.activeElement && document.activeElement.closest("#textView p[data-i]"));
  try { await lastSave; } catch (e) { /* (sendEdit has said so) */ }
}

// editing in the page itself: in edit mode every paragraph is a box to type in (select, type, Delete, paste work as in any editor);
// leaving a paragraph saves it (all text removed: the paragraph is taken out)
function armParagraphs() {
  document.querySelectorAll("#textView p[data-i]").forEach(p => {
    if (!S.editing) { p.removeAttribute("contenteditable"); return; }
    const shown = S.paras[+p.dataset.i];
    if (shown === undefined) return;
    p.textContent = shown;
    p.dataset.shown = shown;
    p.dataset.doc = S.doc.id;
    p.contentEditable = "plaintext-only";
    p.tabIndex = 0;
    if (p.contentEditable !== "plaintext-only") p.contentEditable = "true";
    p.spellcheck = false;
    p.setAttribute("autocorrect", "off");
    p.setAttribute("autocomplete", "off");
    p.setAttribute("role", "textbox"); p.setAttribute("aria-multiline", "true");
    p.setAttribute("aria-label", `بند ${fa(+p.dataset.i + 1)}، قابل ویرایش`);
  });
}
$("textView").addEventListener("focusout", e => { saveParagraph(e.target.closest && e.target.closest("p[data-i]")); });
async function saveParagraph(p) {
  if (!S.editing || !p || p.dataset.shown === undefined) return;
  if (!S.doc || p.dataset.doc !== S.doc.id) return;
  const shown = p.dataset.shown;
  const text = p.innerText.replace(/\u00a0/g, " ").trim();
  p.dataset.shown = text;
  if (text === shown.trim()) return;
  // (all its text erased: the paragraph is taken out at once. No question is asked here: a question put while the focus
  // leaves the paragraph was answered «no» by the window itself, and the text came back)
  if (await sendEdit({ kind: "paragraph", shown, text })) toast(text ? "بند ذخیره شد." : "بند حذف شد. با «برگرداندن آخرین تغییر» آن را برگردانید.");
  else renderText();   // (not saved: the page shows what is kept, not what was typed)
}
$("textView").addEventListener("keydown", e => {
  const p = e.target.closest && e.target.closest("p[data-i]");
  if (S.editing && p && e.key === "Escape") { p.textContent = p.dataset.shown; p.blur(); }
});
function openWordEditor(from) {
  const position = currentPiece();
  pronunciation.resume = reader.active && !reader.paused && position && position.page === S.page
    ? { doc: S.doc && S.doc.id, page: position.page, para: position.p, start: position.start || 0 }
    : null;
  const selection = getSelection(), node = selection && selection.anchorNode;
  const element = node && (node.nodeType === 1 ? node : node.parentElement);
  const selectedParagraph = element && element.closest('p[data-i]');
  const paragraph = selectedParagraph ? S.paras[+selectedParagraph.dataset.i] : position && position.page === S.page ? S.paras[position.p] : "";
  const word = typeof from === "string" ? from : document.querySelector('.w.now')?.textContent || "";
  $("edFrom").value = word; $("edTo").value = "";
  const at = paragraph ? Math.max(0, paragraph.indexOf(word)) : 0;
  $("wordContext").textContent = paragraph ? (at > 90 ? "…" : "") + paragraph.slice(Math.max(0, at - 90), at + 170) + (paragraph.length > at + 170 ? "…" : "") : "";
  $("wordContext").hidden = !paragraph;
  stopReading();
  openPanel("wordPanel");
  ($("edFrom").value ? $("edTo") : $("edFrom")).focus({ preventScroll: true });
}
$("editBtn").onclick = () => {
  const position = currentPiece();
  const paragraphs = [...$("textView").querySelectorAll('p[data-i]')];
  const anchor = position && position.page === S.page ? paragraphs.find(p => +p.dataset.i === position.p)
    : paragraphs.find(p => p.getBoundingClientRect().bottom > document.querySelector('.bar').getBoundingClientRect().bottom);
  const index = anchor && anchor.dataset.i, y = anchor && anchor.getBoundingClientRect().top;
  stopReading();
  S.editing = !S.editing;
  document.body.classList.toggle("editing-text", S.editing);
  $("editBar").hidden = !S.editing;
  $("textView").classList.toggle("editing", S.editing);
  $("editBtn").classList.toggle("primary", S.editing);
  renderText(true);
  requestAnimationFrame(() => {
    const next = index == null ? null : $("textView").querySelector(`p[data-i="${index}"]`);
    if (next) window.scrollBy(0, next.getBoundingClientRect().top - y);
  });
  if (S.editing) {
    stopReading();
    if (S.view !== "text") { S.view = "text"; syncChrome(); }
    if (S.doc) jget(`/api/edits?doc=${S.doc.id}`).then(r => { $("edInfo").textContent = r.edits ? `${fa(r.edits)} ویرایش در این کتاب` : ""; $("edUndo").disabled = !r.canUndo; }).catch(() => {});
  }
};
$("edWordBtn").onclick = () => openWordEditor(getSelection().toString().trim().split(/\s+/)[0] || undefined);
$("edMarks").onclick = () => openPronunciation($("edFrom").value);
$("edDone").onclick = () => $("editBtn").click();
// the word is always read with the linking «ـِ» (ezafe): «کتاب» becomes «کتابِ» in this book's text (a word correction, so it also reaches the MP3 and the PDF)
async function addEzafe(w) {
  w = (w || "").trim().replace(/\u0650$/, "");
  if (!w) return false;
  return await sendEdit({ kind: "word", from: w, to: w + "\u0650" });
}
$("edEzafe").onclick = async () => {
  const w = $("edFrom").value.trim();
  if (!w) return toast("اول کلمه را بنویسید.");
  if (!await addEzafe(w)) return;
  $("wordPanel").hidden = true;
  toast("«" + w + "» از این پس در همه‌ی کتاب‌ها با کسره‌ی اضافه خوانده می‌شود.");
  sayWord(w + "\u0650 من");
};
$("edWord").onclick = async () => {
  if (!$("edFrom").value.trim()) return toast("کلمه‌ی فعلی را انتخاب کنید یا بنویسید.");
  if (await sendEdit({ kind: "word", from: $("edFrom").value, to: $("edTo").value })) { $("edFrom").value = ""; $("edTo").value = ""; $("wordPanel").hidden = true; toast("اصلاح کلمه ذخیره شد."); }
};
$("edReset").onclick = async () => {
  if (await askConfirm("همه‌ی ویرایش‌های این کتاب و همه‌ی کلمه‌های اصلاح‌شده‌ی کتاب‌ها پاک شود؟") && await sendEdit({ kind: "reset" })) toast("ویرایش‌ها پاک شد.");
};
$("edUndo").onclick = async () => { if (await sendEdit({ kind: "undo" })) toast("آخرین تغییر برگردانده شد."); };


/* ---------------- a text typed or pasted: read aloud and saved as sound ---------------- */
syncExportControls();
$("m4aLabel").hidden = /Android|iPhone|iPad/i.test(navigator.userAgent);   // (the phones have no M4A maker)
// (Windows: no MP3 and no M4A maker yet: WAV)
if (/Windows/i.test(navigator.userAgent)) {
  $("m4aLabel").hidden = true; $("mp3Label").hidden = true;
  document.querySelector("input[name=afmt][value=wav]").checked = true;
  { const n = [...$("mp3Btn").childNodes].reverse().find(x => x.nodeType === 3); if (n) n.textContent = "ذخیره‌ی صدا"; } // (only the words: the icon stays)
}
let lastTypedKey = "";
function syncTypeControls(statusMsg) {
  const btn = $("typeRead"), stop = $("typeStop"), st = $("typeReadStatus");
  if (!btn) return;
  const inType = $("typePanel") && !$("typePanel").hidden && S.doc && S.doc.isTyped;
  if (inType && reader.active) {
    btn.textContent = reader.paused ? "▶ ادامه" : "❚❚ مکث";
    if (stop) stop.hidden = false;
  } else {
    btn.textContent = "▶ خواندن";
    if (stop) stop.hidden = true;
  }
  if (st) {
    if (statusMsg !== undefined) {
      st.textContent = statusMsg;
      st.hidden = !statusMsg;
    } else if (!inType || !reader.active) {
      st.textContent = "";
      st.hidden = true;
    }
  }
}
window.syncTypeControls = syncTypeControls;
function exitEditMode() {
  if (!S.editing) return;
  S.editing = false;
  document.body.classList.remove("editing-text");
  if ($("editBar")) $("editBar").hidden = true;
  if ($("textView")) $("textView").classList.remove("editing");
  if ($("editBtn")) $("editBtn").classList.remove("primary");
}
function closeCurrentDoc(clearTypedBox = false, toastMsg = "") {
  exitEditMode();
  resetPdfFrame();
  picturesGiven.clear();
  const wasTyped = !!(S.doc && S.doc.isTyped), which = S.doc ? "?doc=" + S.doc.id : "";
  stopReading(false);
  if (sleepTimer.untilPage) clearSleep();
  if (clearTypedBox || wasTyped) {
    if (clearTypedBox && $("typeText")) $("typeText").value = "";
    lastTypedKey = "";
  }
  S.doc = null;
  S.page = 1;
  S.paras = [];
  S.pageDone = true;
  S.letters = null;
  S.loadSeq++;
  if ($("textView")) { $("textView").replaceChildren(); $("textView").hidden = true; }
  if ($("pageView")) $("pageView").hidden = true;
  if ($("fileName")) { $("fileName").textContent = ""; $("fileName").title = ""; }
  if ($("note")) { $("note").replaceChildren(); $("note").hidden = true; }
  updatePrepBanner("", -1, "", false);
  clearPageImgCache();
  pageBoxesMap.clear();
  pdfBoxes.clear();
  pageCache.clear();
  $("welcome").hidden = false;
  showRecent();
  syncChrome();
  setPlayButton();
  syncTypeControls("");
  closing = closing.then(() => jpost("/api/close" + which, {})).catch(() => {});
  if (toastMsg) toast(toastMsg);
}
if ($("closeDocBtn")) $("closeDocBtn").onclick = () => {
  const isTyped = !!(S.doc && S.doc.isTyped);
  closeCurrentDoc(isTyped, isTyped ? "متن پاک شد." : "");
};
if ($("closeTextBtn")) $("closeTextBtn").onclick = () => {
  const isTyped = !!(S.doc && S.doc.isTyped);
  if ($("moreTools")) $("moreTools").open = false;
  if ($("bookTools")) $("bookTools").open = false;
  closeCurrentDoc(isTyped, isTyped ? "متن پاک شد." : "");
};
async function openTyped(stayInPanel = false) {
  const t = $("typeText").value.trim();
  if (!t) { toast("اول متنی بنویسید."); return false; }
  const fg = $("typeFinglish") && $("typeFinglish").checked ? "1" : "0";
  return openingAlone(async () => {
    if (stayInPanel) syncTypeControls("در حال آماده‌سازی صدا…");
    else stopReading();
    await closing;
    const d = await (await api("/api/open?source=typed&finglish=" + fg + "&name=" + encodeURIComponent("متن من.txt"), { method: "POST", body: new TextEncoder().encode(t).buffer })).json();
    if (d.error) { syncTypeControls(""); toast(d.error); return false; }
    resetPdfFrame();
    lastTypedKey = t + "|" + fg;
    if (sleepTimer.untilPage) clearSleep();
    exitEditMode();
    S.doc = d; S.page = 1; S.view = "text"; S.letters = null;
    pageCache.clear();
    $("fileName").textContent = bookName(d.name);
    $("from").value = fa(1); $("to").value = fa(d.pages);
    $("welcome").hidden = true;
    note("متن شما آماده است. با «خواندن» بشنوید، با «نوشتن متن» ویرایش کنید، یا با دکمه‌ی روبه‌رو آن را پاک کنید.", false, {
      id: "clearTypedBannerBtn",
      label: "پاک کردن متن",
      onClick: () => closeCurrentDoc(true, "متن پاک شد."),
    });
    if (stayInPanel) {
      const r = await jget(`/api/page?doc=${d.id}&n=1&rev=${!!S.settings.reversed}&yeh=${!!S.settings.persianYeh}&tr=false`);
      S.paras = r.paragraphs || [];
      S.pageDone = true;
      renderText();
      syncChrome();
      return true;
    }
    loadLengths();
    $("typePanel").hidden = true;
    await loadPage(1);
    return S.doc === d;
  });
}

// ---- speech to text: a sound file or a live recording written down in Farsi
let sttBusy = false, sttRec = null;
const sttSay = m => { $("sttStatus").textContent = m; };
const sttMMSS = s => fa(String(Math.floor(s / 60)).padStart(2, "0")) + ":" + fa(String(Math.floor(s % 60)).padStart(2, "0"));
async function sttRun(path, body) {
  sttBusy = true; $("sttFile").disabled = $("sttLive").disabled = true; $("sttCancel").hidden = false;
  try {
    await api(path, { method: "POST", body });
    let r;
    for (;;) {
      r = await (await api("/api/stt_status")).json();
      if (r.state === "loading") sttSay("مدل آماده می‌شود…");
      else if (r.state === "working") sttSay(`در حال نوشتن… بخش ${fa(r.done)} از ${fa(r.total)}`);
      if (r.state === "done" || r.state === "error") break;
      await sleep(700);
    }
    if (r.state === "error") throw new Error(r.error || "نوشتن ناموفق بود.");
    if (!r.text) { sttSay("گفتاری شنیده نشد."); return; }
    const box = $("typeText");
    box.value = (box.value.trim() ? box.value.replace(/\s+$/, "") + "\n\n" : "") + r.text;
    sttSay("نوشتن تمام شد. متن را بخوانید و در صورت لزوم ویرایش کنید.");
  } catch (e) { sttSay("خطا: " + errorText(e)); }
  finally { sttBusy = false; $("sttFile").disabled = $("sttLive").disabled = false; $("sttCancel").hidden = true; }
}
$("sttFile").onclick = () => { if (!sttBusy) $("sttInput").click(); };
$("sttInput").onchange = async () => {
  const f = $("sttInput").files[0]; $("sttInput").value = "";
  if (!f || sttBusy) return;
  if (f.size > 400 * 1024 * 1024) { sttSay("فایل صوتی خیلی بزرگ است."); return; }
  sttSay("فایل خوانده می‌شود…");
  await sttRun("/api/stt_start?lang=fa&name=" + encodeURIComponent(f.name), await f.arrayBuffer());
};
$("sttCancel").onclick = () => { api("/api/stt_cancel", { method: "POST", body: "" }).catch(() => {}); sttSay("انصراف داده شد؛ آنچه نوشته شده بود می‌آید…"); };
$("sttLive").onclick = async () => {
  if (sttBusy) return;
  if (sttRec) { sttRec.stop = true; return; }
  let mic;
  try { mic = await openMicrophone($("typePanel"), { echoCancellation: false, noiseSuppression: true, autoGainControl: true }); }
  catch (e) { sttSay("به میکروفون دسترسی نیست."); return; }
  if (!mic) return;
  const { stream, ctx } = mic, src = ctx.createMediaStreamSource(stream), node = ctx.createScriptProcessor(4096, 1, 1);
  const sink = ctx.createGain(); sink.gain.value = 0;
  const ratio = ctx.sampleRate / 16000, chunks = [];
  let idx = 0, acc = 0, cnt = 0, outN = 0, cur = [];
  // 16 kHz, 16-bit, made as the recording goes (an hour of speech stays about 115 MB)
  node.onaudioprocess = e => {
    const d = e.inputBuffer.getChannelData(0);
    for (let i = 0; i < d.length; i++) {
      acc += d[i]; cnt++; idx++;
      if (idx >= (outN + 1) * ratio) { cur.push(Math.max(-1, Math.min(1, acc / cnt)) * 32767); acc = 0; cnt = 0; outN++; }
    }
    if (cur.length >= 16000) { chunks.push(Int16Array.from(cur)); cur = []; }
  };
  src.connect(node); node.connect(sink); sink.connect(ctx.destination);
  sttRec = { stop: false, cancel: false };
  const onVis = () => { if (document.hidden || document.body.classList.contains("locked")) { if (sttRec) { sttRec.cancel = true; sttRec.stop = true; } } };
  document.addEventListener("visibilitychange", onVis);
  $("sttLive").textContent = "■ پایان ضبط"; $("sttFile").disabled = true;
  const t0 = Date.now();
  while (!sttRec.stop && Date.now() - t0 < 2 * 3600 * 1000) { sttSay("در حال ضبط… " + sttMMSS((Date.now() - t0) / 1000) + " (برای پایان، «پایان ضبط» را بزنید)"); await sleep(250); }
  document.removeEventListener("visibilitychange", onVis);
  const cancelled = !!sttRec.cancel;
  node.disconnect(); sink.disconnect(); src.disconnect(); stream.getTracks().forEach(t => t.stop()); ctx.close();
  sttRec = null; $("sttLive").textContent = "🎤 ضبط و نوشتن"; $("sttFile").disabled = false;
  if (cancelled) { chunks.forEach(c => c.fill(0)); cur.length = 0; sttSay(""); return; }
  if (cur.length) chunks.push(Int16Array.from(cur));
  const all = new Int16Array(chunks.reduce((n, c) => n + c.length, 0)); let at = 0;
  for (const c of chunks) { all.set(c, at); at += c.length; }
  if (all.length < 16000) { sttSay("ضبط خیلی کوتاه بود."); return; }
  sttSay("ضبط تمام شد؛ نوشتن شروع می‌شود…");
  await sttRun("/api/stt_start?lang=fa&pcm=1", all.buffer);
};
const showType = () => { openPanel("typePanel"); syncTypeControls(); $("typeText").focus(); };
$("typeBtn").onclick = showType;
$("typeBtn2").onclick = showType;
let typeBusy = false;
$("typeRead").onclick = async () => {
  if (typeBusy) return;
  ensureAudio();
  const curText = $("typeText").value.trim();
  const fg = $("typeFinglish") && $("typeFinglish").checked ? "1" : "0";
  if (!curText) return toast("اول متنی بنویسید.");
  // If already reading this exact typed text inside "نوشتن متن", toggle pause/resume directly (works even while #docTools is inert!)
  if (reader.active && S.doc && S.doc.isTyped && (curText + "|" + fg) === lastTypedKey) {
    if (window.togglePause) window.togglePause();
    else if (actx) {
      reader.paused = !reader.paused;
      if (reader.paused) actx.suspend(); else actx.resume();
      setPlayButton();
    }
    syncTypeControls(reader.paused ? "خواندن مکث شد." : "در حال خواندن متن شما…");
    return;
  }
  typeBusy = true;
  $("typeRead").disabled = true;
  try {
    if (await openTyped(true) && S.paras.length) {
      syncTypeControls("در حال ساختن صدای متن شما…");
      await readFrom(0, 0, { reason: "در حال ساختن صدای متن شما…" });
    }
  } catch (e) {
    syncTypeControls("");
    toast(errorText(e, "خواندن متن شروع نشد."));
  } finally {
    typeBusy = false;
    $("typeRead").disabled = false;
  }
};
if ($("typeStop")) $("typeStop").onclick = () => { stopReading(false); syncTypeControls(""); };
if ($("typeClear")) $("typeClear").onclick = () => {
  $("typeText").value = "";
  lastTypedKey = "";
  if (S.doc && S.doc.isTyped) closeCurrentDoc(true, "متن پاک شد.");
  else { stopReading(false); syncTypeControls(""); }
  $("typeText").focus();
};
if ($("typePanel")) {
  new MutationObserver(() => {
    if (!$("typePanel").hidden) return;
    if (sttRec) sttRec.stop = true;  // (the microphone goes off with its window; what was said until then is still written down)
    if (!$("typeText").value.trim() && S.doc && S.doc.isTyped) closeCurrentDoc(true);
  }).observe($("typePanel"), { attributes: true, attributeFilter: ["hidden"] });
}
$("typeSave").onclick = async () => { try { if (await openTyped(false)) openSave("mp3"); } catch (e) { toast(errorText(e)); } };

/* ---------------- editing the text by voice: for people who cannot see the screen well ---------------- */
// The user says a command; the app repeats what it understood, in a spoken sentence, and asks «درست است؟»; only «بله» changes the text.
let voiceBusy = false, voiceHelped = false;
const buzz = ms => { try { navigator.vibrate && navigator.vibrate(ms); } catch (e) {} };
const vstatus = t => { const b = $("voiceStatus"); b.textContent = t; b.hidden = !t; };
async function speakWait(text) {
  const ctx = ensureAudio();
  try {
    const r = await api("/api/tts", { method: "POST", headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ text, voice: S.settings.voice, speed: S.settings.speed, quick: true }) });
    const buf = await r.arrayBuffer();
    if (buf.byteLength > 44) {
      if (ctx.state === "suspended") await ctx.resume();
      const decoded = await ctx.decodeAudioData(buf.slice(0));
      await new Promise(done => {
        const src = ctx.createBufferSource();
        src.buffer = decoded;
        src.connect(ctx.destination);
        const t = setTimeout(done, Math.min(25000, Math.ceil(decoded.duration * 1000) + 1200));
        src.onended = () => { clearTimeout(t); done(); };
        src.start();
      });
      await sleep(300); // let speaker reverberation settle before opening the microphone
      return;
    }
  } catch (_) {}
  try {
    const url = await ttsUrl(text);
    audio.src = url;
    await new Promise(done => {
      let settled = false;
      const finish = () => { if (settled) return; settled = true; clearTimeout(tm); audio.removeEventListener("ended", finish); audio.removeEventListener("error", finish); done(); };
      const tm = setTimeout(finish, 25000);
      audio.addEventListener("ended", finish, { once: true });
      audio.addEventListener("error", finish, { once: true });
      audio.play().catch(finish);
    });
    await sleep(300);
  } catch (_) {}
}
// one recording from the microphone, until the user stops speaking (or the time is up); the recognizer's answer: {text, cmd, yes}
async function listenOnce(maxMs, mode, endQuiet = 1.35, opts = {}) {
  // (`over`: whether the reader has ended it meanwhile, as by shutting the window that listens: the microphone goes off at once)
  const over = opts.over || (() => false);
  // (a panel with its own status line asks for quiet: the voice-editing bubble stays shut)
  const show = opts.quiet ? () => {} : vstatus;
  // echoCancellation: false avoids Android WebView / Bluetooth AEC muting the user right after prompt speech!
  const stream = await navigator.mediaDevices.getUserMedia({ audio: { echoCancellation: false, noiseSuppression: true, autoGainControl: true } });
  let ctx, src, node, sink, rate = 16000, hidden = document.hidden || document.body.classList.contains("locked");
  const chunks = [], t0 = Date.now();
  let heard = false, quiet = 0, floor = 0.008, floorInit = false, seen = 0, maxRms = 0;
  const left = () => { if (document.hidden || document.body.classList.contains("locked")) { hidden = true; stream.getTracks().forEach(track => track.stop()); } };
  document.addEventListener('visibilitychange', left);
  try {
    if (hidden) throw new Error("برای ویرایش با صدا، برنامه را روی صفحه نگه دارید.");
    ctx = new (window.AudioContext || window.webkitAudioContext)();
    try { await ctx.resume(); } catch (e) {}
    rate = ctx.sampleRate;
    src = ctx.createMediaStreamSource(stream); node = ctx.createScriptProcessor(4096, 1, 1);
    sink = ctx.createGain(); sink.gain.value = 0;
    node.onaudioprocess = e => {
      const d = e.inputBuffer.getChannelData(0); chunks.push(new Float32Array(d));
      let sum = 0; for (let i = 0; i < d.length; i++) sum += d[i] * d[i];
      const rms = Math.sqrt(sum / d.length), secs = d.length / ctx.sampleRate;
      seen += secs;
      // Ignore the initial 100ms mic-open pop so it never poisons the noise floor
      if (seen < 0.10) return;
      if (rms > maxRms) maxRms = rms;
      if (!floorInit) { floor = Math.min(0.02, Math.max(0.002, rms)); floorInit = true; }
      else if (!heard) { floor = floor * 0.85 + Math.min(rms, floor * 1.15) * 0.15; }
      const thr = Math.max(0.006, Math.min(0.032, floor * 2.1));
      if (rms > thr) {
        if (!heard) { heard = true; show("🎤 صدایتان را می‌شنوم…"); }
        quiet = 0;
      } else if (heard) {
        quiet += secs;
      }
    };
    src.connect(node); node.connect(sink); sink.connect(ctx.destination);
    while (!hidden && !over() && !document.body.classList.contains("locked") && Date.now() - t0 < maxMs && !(heard && quiet > endQuiet) && !(!heard && Date.now() - t0 > 7500)) await sleep(100);
    if (document.body.classList.contains("locked")) hidden = true;
    if (hidden) throw new Error("ضبط با خروج از برنامه متوقف شد. دوباره تلاش کنید.");
    if (over()) { hidden = true; throw new Error("ضبط متوقف شد."); }
  } finally {
    document.removeEventListener('visibilitychange', left);
    stream.getTracks().forEach(track => track.stop());
    try { if (node) node.disconnect(); } catch (_) {}
    try { if (sink) sink.disconnect(); } catch (_) {}
    try { if (src) src.disconnect(); } catch (_) {}
    if (ctx) ctx.close().catch(() => {});
    if (hidden) chunks.forEach(chunk => chunk.fill(0));
  }
  const all = new Float32Array(chunks.reduce((n, c) => n + c.length, 0)); let at = 0;
  for (const c of chunks) { all.set(c, at); at += c.length; }
  // Drop first 100ms mic-open click before computing peak & sending to Vosk
  const trim = Math.min(Math.floor(rate * 0.10), Math.max(0, all.length - Math.floor(rate * 0.4)));
  const sig = trim > 0 ? all.subarray(trim) : all;
  let peak = 0;
  { const bins = new Uint32Array(1001);
    for (let i = 0; i < sig.length; i++) bins[Math.floor(Math.min(1, Math.abs(sig[i])) * 1000)]++;
    let acc = 0; const want = sig.length * 0.995;
    for (let b = 0; b <= 1000; b++) { acc += bins[b]; if (acc >= want) { peak = (b + 1) / 1000; break; } } }
  // Only skip Vosk if the microphone captured pure silence (never throw away quiet speech!)
  if (!heard && peak < 0.0025 && maxRms < 0.002) {
    show("صدایی از میکروفون دریافت نشد.");
    return { text: "", cmd: null, yes: false, go: null, silent: true };
  }
  show("در حال تشخیص گفتار…");
  if (opts.sending) opts.sending();
  const gain = peak > 0.001 ? Math.min(35, 0.72 / peak) : 1;
  // 16 kHz, 16-bit: each output sample is the mean of the input samples it covers
  const ratio = rate / 16000, out = new Int16Array(Math.floor(sig.length / ratio));
  for (let i = 0; i < out.length; i++) {
    const a = Math.floor(i * ratio), b = Math.max(a + 1, Math.floor((i + 1) * ratio));
    let m = 0; for (let k = a; k < b && k < sig.length; k++) m += sig[k];
    out[i] = Math.max(-1, Math.min(1, gain * m / (b - a))) * 32767;
  }
  const r = await (await api("/api/listen?mode=" + mode + "&doc=" + encodeURIComponent(S.doc ? S.doc.id : "") + (opts.query || ""), { method: "POST", body: out.buffer })).json();
  // (what was heard is shown, so a person who can see a little, or a helper, sees what went wrong)
  if (r.text !== undefined) show("شنیدم: «" + (clean(r.text) || "—") + "»");
  return r;
}
function currentPiece() {
  const native = reader.nativePosition;
  if (native && native.para >= 0) return { page: native.page, p: native.para, start: native.start, end: native.end };
  const p = reader.active ? pieceNow() : null;
  return p && p.p >= 0 ? { page: p.page, p: p.p, start: p.start, end: p.end } : null;
}
const clean = t => (t || "").replace(/\[unk\]/g, " ").replace(/\s+/g, " ").trim();
let voiceTalk = null;
async function voiceEdit() {
  if (voiceTalk) { voiceTalk.ended = true; return; }
  if (voiceBusy || !S.doc) return;
  voiceBusy = true;
  // (it ends at once, and its microphone goes off, when its button is pressed again, the book is shut or a window is opened)
  const doc = S.doc.id, talk = voiceTalk = { ended: false };
  const over = () => talk.ended || !S.doc || S.doc.id !== doc || !!document.querySelector(".panel:not([hidden])");
  // «این کلمه» is the word being read now (marked on the page)
  const curEl = document.querySelector(".w.now");
  const curWord = curEl ? clean(curEl.textContent.replace(/[^\p{L}\u200c]/gu, "")) : "";
  const cur = currentPiece();
  stopReading();
  const ask = async (say, show, mode, ms, endQuiet) => {
    vstatus(show); if (say && !over()) await speakWait(say);
    if (over()) throw new Error("");
    vstatus("گوش می‌دهم…\n" + show); return await listenOnce(ms, mode, endQuiet, { over });
  };
  const stop = async m => { vstatus(m); await speakWait(m); };
  // (a yes or no: if it was neither heard as a «no» nor as a «yes» — noise, a word run together — it is asked once more)
  const askYes = async (say, show, ms) => {
    let r = await ask(say, show, "yes", ms);
    if (!r.yes && !/(?:^|\s)(?:نه|خیر|نادرست|لغو|غلط)(?:\s|$)/.test(r.text || "")) r = await ask("متوجه نشدم. بله یا خیر؟", show, "yes", ms);
    return r;
  };
  const theWord = async () => curWord || clean((await ask("کدام کلمه؟", "کدام کلمه؟ آن را بگویید", "book", 9000)).text);
  try {
    vstatus("در حال آماده شدن…");
    let r1 = await ask("بفرمایید.", "بگویید، مثلاً: «تلفظ این کلمه را درست کن» · «کسره‌ی اضافه» · «این بند را عوض کن» · «این کلمه را جدا کن» · «این کلمه را عوض کن» · «این بند را حذف کن»", "cmd", 10000);
    // (not understood, or nothing heard — show what was heard or if mic was silent before asking once more)
    if (!r1.cmd) {
      const heardTxt = clean(r1.text);
      const retryMsg = r1.silent
        ? "صدایی نشنیدم. دوباره نزدیک‌تر به میکروفون بگویید."
        : (heardTxt ? `شنیدم «${heardTxt}» اما متوجه دستور نشدم. دوباره بگویید.` : "متوجه نشدم. دوباره بگویید.");
      r1 = await ask(r1.silent ? "صدایی نشنیدم. دوباره بگویید." : "متوجه نشدم. دوباره بگویید.", retryMsg + "\nمثلاً: «تلفظ این کلمه» · «کسره‌ی اضافه» · «این بند را عوض کن»", "cmd", 10000);
    }
    const kind = r1.cmd;
    if (!kind) { await stop("متوجه نشدم."); return; }
    let q, apply;
    if (kind === "rewrite") {
      // the whole paragraph being read is said again by the user, in their own words
      const shown = cur && cur.page === S.page ? S.paras[cur.p] : undefined;
      if (shown === undefined) { await stop("بندی در حال خواندن نبود."); return; }
      const r5 = await ask("متن تازه‌ی این بند را بگویید. وقتی تمام شد، چند ثانیه ساکت بمانید.", "متن تازه‌ی این بند را بگویید؛ در پایان چند ثانیه ساکت بمانید", "free", 55000, 2.4);
      const newText = clean(r5.text);
      if (!newText) { await stop("متنی نشنیدم."); return; }
      vstatus("شنیدم:\n«" + newText + "»");
      await speakWait(newText);
      const r6 = await askYes("این متن جای بند فعلی بیاید؟ بگویید بله یا خیر.", "شنیدم:\n«" + newText + "»\nجای این بند بیاید؟ بله یا خیر", 7000);
      if (r6.yes && await sendEdit({ kind: "paragraph", shown, text: newText })) {
        buzz(80); await stop("انجام شد.");
        if (cur && cur.page === S.page && S.paras.length) { ensureAudio(); readFrom(Math.min(cur.p, S.paras.length - 1)); }
      } else { await stop("انجام نشد."); }
      return;
    }
    if (kind === "paragraph") {
      const shown = cur && cur.page === S.page ? S.paras[cur.p] : undefined;
      if (shown === undefined) { await stop("بندی در حال خواندن نبود."); return; }
      q = "این بند حذف شود؟";
      apply = () => sendEdit({ kind: "paragraph", shown, text: "" });
    } else {
      const w = await theWord();
      if (!w) { await stop("کلمه را نشنیدم."); return; }
      if (kind === "ezafe") {
        const q2 = `«${w}» با کسره‌ی اضافه خوانده شود؟ بله یا خیر؟`;
        const r4 = await askYes(q2, q2, 7000);
        if (r4.yes && await addEzafe(w)) { buzz(80); vstatus("انجام شد."); await speakWait(w + "\u0650 من"); await stop("ذخیره شد."); } else { await stop("انجام نشد."); }
        return;
      }
      if (kind === "say") {
        const p = clean((await ask("چطور؟", `«${w}» چطور خوانده شود؟ بگویید`, "free", 9000)).text);
        if (!p) { await stop("نشنیدم."); return; }
        const before = S.settings.lexicon || {};
        await saveLexicon({ ...before, [w]: p });
        vstatus(`«${w}» ← «${p}»`);
        await speakWait(w);
        // (ended before an answer: as before)
        const r3 = await askYes("درست شد؟", "درست شد؟ بله یا خیر", 7000).catch(async e => { await saveLexicon(before); throw e; });
        if (r3.yes) { buzz(80); await stop("ذخیره شد."); } else { await saveLexicon(before); await stop("برگردانده شد."); }
        return;
      }
      let to = "";
      if (kind === "split") {
        to = clean((await ask("دو کلمه را جدا بگویید.", `«${w}» به چه دو کلمه‌ای جدا شود؟ بگویید`, "free", 9000)).text);
        if (!to) { await stop("نشنیدم."); return; }
        q = `«${w}» به «${to}» تبدیل شود؟`;
      } else if (kind === "replace") {
        to = clean((await ask("با چه کلمه‌ای؟", `«${w}» با چه کلمه‌ای عوض شود؟ بگویید`, "free", 9000)).text);
        if (!to) { await stop("نشنیدم."); return; }
        q = `«${w}» به «${to}» تبدیل شود؟`;
      } else {
        q = `«${w}» حذف شود؟`;
      }
      apply = () => sendEdit({ kind: "word", from: w, to });
    }
    const r2 = await askYes(q + " بله یا خیر؟", q, 7000);
    if (r2.yes && await apply()) {
      buzz(80);
      await stop(typeof lastFound === "number" && (kind === "replace" || kind === "delete" || kind === "split") ? (lastFound ? `انجام شد. در ${lastFound} جای کتاب عوض شد.` : "انجام شد، اما این کلمه جای دیگری در کتاب پیدا نشد.") : "انجام شد.");
      if (cur && cur.page === S.page && S.paras.length) { ensureAudio(); readFrom(Math.min(cur.p, S.paras.length - 1)); }
    } else {
      await stop("انجام نشد.");
    }
  } catch (e) {
    const denied = e && (e.name === "NotAllowedError" || e.name === "SecurityError");
    vstatus(over() ? "" : denied ? "برنامه به میکروفون دسترسی ندارد. در تنظیمات دستگاه اجازه‌ی میکروفون را بدهید." : "خطا: " + errorText(e));
  } finally {
    voiceBusy = false; voiceTalk = null;
    setTimeout(() => { if (!voiceBusy) vstatus(""); }, 5000);
  }
}
$("voiceBtn").onclick = voiceEdit;

// ---- the writing window can be made wider or narrower (the width is remembered)
(function () {
  const grip = $("typeGrip"), body = document.querySelector("#typePanel .panel-body");
  const lim = w => Math.max(340, Math.min(window.innerWidth - 40, w));
  const set = (w, save) => {
    if (w == null) { body.style.width = ""; try { localStorage.removeItem("khana-type-width"); } catch (e) {} return; }
    body.style.width = lim(w) + "px";
    if (save) { try { localStorage.setItem("khana-type-width", String(Math.round(lim(w)))); } catch (e) {} }
  };
  try { const w = +localStorage.getItem("khana-type-width"); if (w > 0) set(w, false); } catch (e) {}
  const rtl = () => getComputedStyle(document.documentElement).direction === "rtl";
  grip.addEventListener("pointerdown", e => {
    grip.setPointerCapture(e.pointerId); grip.classList.add("drag"); e.preventDefault();
  });
  grip.addEventListener("pointermove", e => {
    if (!grip.classList.contains("drag")) return;
    set(rtl() ? window.innerWidth - e.clientX : e.clientX, false);
  });
  const end = e => { if (!grip.classList.contains("drag")) return; grip.classList.remove("drag"); set(body.getBoundingClientRect().width, true); };
  grip.addEventListener("pointerup", end); grip.addEventListener("pointercancel", end);
  grip.addEventListener("dblclick", () => set(null));
  grip.addEventListener("keydown", e => {
    const step = e.shiftKey ? 120 : 40, w = body.getBoundingClientRect().width;
    // (toward the page's middle is wider: left in Farsi, where the window stands at the right)
    const wider = rtl() ? "ArrowLeft" : "ArrowRight", narrower = rtl() ? "ArrowRight" : "ArrowLeft";
    if (e.key === wider) { set(w + step, true); e.preventDefault(); }
    else if (e.key === narrower) { set(w - step, true); e.preventDefault(); }
    else if (e.key === "Home") { set(null); }
  });
})();

// Android's Back, as Escape on a computer: what lies uppermost is shut, one thing at a time (a question is answered «no»). False:
// nothing is open, and the app goes down; a book being read reads on.
window.khanaBack = function () {
  if (document.body.classList.contains("locked")) return false;
  const no = [...document.querySelectorAll(".confirm-back .confirm-no")].pop();
  if (no) { no.click(); return true; }
  // (the windows by the order they were opened in; one shut a moment ago may still be in the list)
  const top = panelStack.filter(p => !p.hidden).pop() || [...document.querySelectorAll(".panel:not([hidden])")].pop();
  if (top) { top.hidden = true; return true; }
  if (window.khanaCloseShelf && window.khanaCloseShelf()) return true;
  if (window.khanaCloseStrip && window.khanaCloseStrip()) return true;  // (the panel over the reading bar)
  const menus = [$("bookTools"), $("moreTools")].filter(m => m && m.open), zoom = $("zoomMenu"), sleepM = $("sleepMenu");
  if (!menus.length && !(zoom && !zoom.hidden) && sleepM.hidden) return false;
  menus.forEach(m => { m.open = false; });
  if (zoom) zoom.hidden = true;
  sleepM.hidden = true; $("sleepBtn").setAttribute("aria-expanded", "false");
  return true;
};

// Track the visual viewport rather than hiding editing controls behind the soft keyboard.
(function () {
  let normalHeight = window.innerHeight;
  function fit() {
    const viewport = window.visualViewport, height = viewport ? viewport.height : window.innerHeight;
    if (!document.activeElement || !document.activeElement.matches('input,textarea,[contenteditable]')) normalHeight = window.innerHeight;
    document.documentElement.style.setProperty('--visual-height', height + 'px');
    document.documentElement.style.setProperty('--visual-top', (viewport ? viewport.offsetTop : 0) + 'px');
    document.body.classList.toggle('keyboard-open', height < normalHeight * 0.8);
  }
  window.addEventListener('resize', fit);
  if (window.visualViewport) { visualViewport.addEventListener('resize', fit); visualViewport.addEventListener('scroll', fit); }
  document.addEventListener('focusin', fit); document.addEventListener('focusout', fit);
  fit();
})();

// Swipe gestures for page navigation: left swipe = next page, right swipe = previous page
(function () {
  let touchStartX = 0, touchStartY = 0;
  document.addEventListener("touchstart", e => {
    if (document.body.classList.contains("locked") || document.querySelector(".panel:not([hidden])") || e.touches.length !== 1 || !S.doc || document.documentElement.classList.contains("android-reader")) { touchStartX = 0; return; }
    touchStartX = e.touches[0].clientX;
    touchStartY = e.touches[0].clientY;
  }, { passive: true });
  document.addEventListener("touchend", e => {
    if (document.body.classList.contains("locked") || document.querySelector(".panel:not([hidden])") || !S.doc || !touchStartX || document.documentElement.classList.contains("android-reader")) return;
    const touchEndX = e.changedTouches[0].clientX;
    const touchEndY = e.changedTouches[0].clientY;
    const dx = touchEndX - touchStartX, dy = touchEndY - touchStartY;
    if (Math.abs(dx) < 50 || Math.abs(dy) > Math.abs(dx)) return; // need significant horizontal swipe
    if (dx > 0 && S.page < S.doc.pages) $("next").click();
    else if (dx < 0 && S.page > 1) $("prev").click();
  }, { passive: true });
})();

// Zoom and rotation controls for PDF viewing
(function () {
  let pdfZoom = 1, rot = 0;
  const updateZoom = z => { if (z !== undefined) pdfZoom = z; applyView(); };
  // (a turned picture keeps its old box in the page: the margins make room for the turned one, and it is shrunk to fit the width)
  const applyView = () => {
    const stage = $("pageStage"), img = $("pageImg");
    stage.style.transform = ""; stage.style.marginBlock = ""; stage.style.marginBottom = "";
    if (pdfZoom === 1 && rot === 0) return;
    const w = img.offsetWidth, h = img.offsetHeight, odd = rot % 180 !== 0;
    const fit = odd && h ? Math.min(1, ($("pageView").clientWidth || w) / h) : 1;
    if (odd) stage.style.marginBlock = ((w * fit * pdfZoom - h) / 2) + "px";
    else if (pdfZoom > 1 && h) stage.style.marginBottom = Math.ceil(h * (pdfZoom - 1)) + "px";
    stage.style.transform = `rotate(${rot}deg) scale(${pdfZoom * fit})`;
    stage.style.transformOrigin = odd ? "center center" : "top center";
  };
  const turn = d => { rot = (rot + d + 360) % 360; applyView(); $("zoomMenu").hidden = true; };
  $("pageImg").addEventListener("load", applyView);
  addEventListener("resize", () => { if (S.doc && S.view === "page") applyView(); });
  window.resetPdfZoom = () => { rot = 0; updateZoom(1); }; // Reset zoom when opening new document
  $("zoomBtn").onclick = e => { const menu = $("zoomMenu"); menu.hidden = !menu.hidden; };
  document.addEventListener("pointerdown", e => { const m = $("zoomMenu"); if (m && !m.hidden && !m.contains(e.target) && !e.target.closest("#zoomBtn")) m.hidden = true; });
  $("zoomOut").onclick = () => { updateZoom(Math.max(0.5, pdfZoom - 0.1)); $("zoomMenu").hidden = true; };
  $("zoomReset").onclick = () => { updateZoom(1); $("zoomMenu").hidden = true; };
  $("rotLeft").onclick = () => turn(-90);
  $("rotRight").onclick = () => turn(90);
  $("zoomIn").onclick = () => { updateZoom(Math.min(3, pdfZoom + 0.1)); $("zoomMenu").hidden = true; };
  // Keyboard shortcuts for zoom: + and - keys (never intercept while locked, in modals, or typing in inputs)
  document.addEventListener("keydown", e => {
    if (!S.doc || S.view !== "page" || document.body.classList.contains("locked")) return;
    if (document.querySelector(".panel:not([hidden])")) return;
    if (e.target && e.target.closest && e.target.closest("input,textarea,select,[contenteditable]")) return;
    if ((e.key === "+" || e.key === "=") && !e.ctrlKey && !e.metaKey) { e.preventDefault(); updateZoom(Math.min(3, pdfZoom + 0.1)); }
    else if (e.key === "-" && !e.ctrlKey && !e.metaKey) { e.preventDefault(); updateZoom(Math.max(0.5, pdfZoom - 0.1)); }
  });
  // Pinch-to-zoom for touch devices
  let lastDistance = 0;
  document.addEventListener("touchmove", e => {
    if (document.body.classList.contains("locked") || document.querySelector(".panel:not([hidden])") || !S.doc || S.view !== "page" || e.touches.length !== 2) { lastDistance = 0; return; }
    const dx = e.touches[0].clientX - e.touches[1].clientX;
    const dy = e.touches[0].clientY - e.touches[1].clientY;
    const distance = Math.hypot(dx, dy);
    if (lastDistance > 0) {
      const scale = distance / lastDistance;
      if (scale > 1.02) updateZoom(Math.min(3, pdfZoom * 1.05));
      else if (scale < 0.98) updateZoom(Math.max(0.5, pdfZoom / 1.05));
    }
    lastDistance = distance;
  }, { passive: true });
  document.addEventListener("touchend", () => { lastDistance = 0; }, { passive: true });
  document.addEventListener("touchcancel", () => { lastDistance = 0; }, { passive: true });
  $("zoomBtn").hidden = true;
})();

// a question with two Persian buttons, drawn on the page (the phone's own confirm box is in English): resolves true for «تأیید»
function askConfirm(message) {
  return new Promise(resolve => {
    const back = document.createElement("div");
    back.className = "confirm-back";
    back.innerHTML = '<div class="confirm-box" role="alertdialog" aria-modal="true" aria-labelledby="confirmMsg"><p id="confirmMsg"></p><div class="confirm-actions"><button type="button" class="confirm-no">انصراف</button><button type="button" class="confirm-yes primary">تأیید</button></div></div>';
    back.querySelector("#confirmMsg").textContent = message;
    const onKey = e => { if (e.key === "Escape") { e.preventDefault(); done(false); } };
    const was = document.activeElement, asked = performance.now();
    const done = ok => { back.remove(); syncModalState(); if (was && was.isConnected) was.focus({ preventScroll: true }); document.removeEventListener("keydown", onKey, true); resolve(ok); };
    back.querySelector(".confirm-no").onclick = () => done(false);
    // (the second tap of a double tap on «حذف» may land here: a «yes» counts once the question can have been seen)
    back.querySelector(".confirm-yes").onclick = () => { if (performance.now() - asked > 400) done(true); };
    document.addEventListener("keydown", onKey, true);
    document.body.appendChild(back);
    syncModalState();
    back.querySelector(".confirm-no").focus();
  });
}

// Keep --dock-height synced to the live bottom player height so text and messages never hide under it on any screen/orientation.
// (In the next frame, not at once: the room made at the page's end can bring a scroll bar, which narrows the player itself.)
(function () {
  const dock = $("docTools");
  if (!dock) return;
  const syncDockHeight = () => {
    const h = dock.hidden ? 0 : Math.ceil(dock.getBoundingClientRect().height);
    document.documentElement.style.setProperty("--dock-height", h + "px");
  };
  // very large letters: if a word does not fit its button, «خواندن» takes a row of its own
  window.fitDock = () => {
    if (dock.hidden) return;
    dock.classList.remove("dock-tall");
    const cut = [...$("dockMain").children].some(b => b.scrollWidth > b.clientWidth + 1);
    dock.classList.toggle("dock-tall", cut);
  };
  if (window.ResizeObserver) new ResizeObserver(() => requestAnimationFrame(() => { window.fitDock(); syncDockHeight(); })).observe(dock);
  addEventListener("resize", syncDockHeight);
  syncDockHeight();
  // (and the height of the bar at the top, so that a menu under it ends on the screen)
  const bar = document.querySelector("header.bar"), syncBar = () => {
    const r = bar.getBoundingClientRect();
    document.documentElement.style.setProperty("--bar-height", Math.ceil(Math.max(r.height, r.bottom)) + "px");
  };
  window.syncBarHeight = syncBar;
  if (window.ResizeObserver) new ResizeObserver(syncBar).observe(bar);
  syncBar();
})();

// Large letters can make a window's heading so tall that it covers what is under it. Then only the row with «بستن» stays
// at the top: the rest of the heading scrolls away.
if (window.ResizeObserver) {
  const heads = new ResizeObserver(all => all.forEach(({ target: h }) => {
    const win = h.parentElement.clientHeight, shut = h.querySelector("[data-close]");
    if (!win || !shut) return;
    const tall = h.offsetHeight > win * .3;
    h.style.alignItems = tall ? "flex-end" : "";
    h.style.top = tall ? Math.min(0, shut.offsetHeight + 24 - h.offsetHeight) + "px" : "";
  }));
  document.querySelectorAll(".panel-head").forEach(h => heads.observe(h));
}

// Privacy hooks called by lock.js when locking/unlocking: stop active mic capture, scrub open book DOM & caches,
// and cleanly re-fetch the current page after unlock.
window.khanaOnLock = () => {
  try { stopReading(); } catch (e) {}
  try { stopRecording(false); } catch (e) {}
  try { clearBrowserClip(); } catch (e) {}
  exitEditMode();
  if (voiceTalk) voiceTalk.ended = true;
  if ($("voiceStatus")) { $("voiceStatus").textContent = ""; $("voiceStatus").hidden = true; }
  if (typeof sttRec !== "undefined" && sttRec) { sttRec.cancel = true; sttRec.stop = true; }
  document.querySelectorAll(".confirm-back .confirm-no").forEach(b => b.click());
  if ($("zoomMenu")) $("zoomMenu").hidden = true;
  if ($("moreTools")) $("moreTools").open = false;
  if ($("bookTools")) $("bookTools").open = false;
  // nothing of the book, and none of the reader's lists, stays in the page under the lock screen: each is drawn again when it is opened
  // (what the reader is writing in «نوشتن متن» stays: it is kept nowhere else)
  bookSearch.run++; clearTimeout(chipTimer); clearTimeout(pageWords.timer);
  for (const id of ["textView", "fileName", "note", "sourceText", "caption", "pageLiveCaption", "marksList", "bookmarkList", "bsList", "bsStatus", "tocList", "tocStatus", "hardList", "doubtList", "misList", "misWords",
    "recentList", "continueName", "continueWhere", "libList", "libNow", "lexList", "wordContext", "pronTitle", "pronLetters", "pronPreview", "pronLookup", "chapterHint", "meanChip", "toast", "srLive"]) $(id).textContent = "";
  for (const id of ["note", "caption", "pageLiveCaption", "recentBooks", "continueCard", "meanChip", "markChip", "toast"]) $(id).hidden = true;
  for (const id of ["q", "bsQ", "tocPage", "lexWord", "lexSay", "pronText", "edFrom", "edTo", "backupPass"]) if ($(id)) $(id).value = "";
  $("fileName").removeAttribute("title");
  for (const b of $("continueCard").querySelectorAll("[aria-label], .recent-del")) if (b.classList.contains("recent-del")) b.remove(); else b.removeAttribute("aria-label");
  Object.assign(pageWords, { key: "", hard: [], doubt: [] });
  Object.assign(misread, { list: [], pick: null, resume: false });
  Object.assign(marks, { key: "", list: [], picked: null });
  if (typeof bookChapters !== "undefined") { bookChapters.doc = ""; bookChapters.list = []; }
  reader.pageParas = {};
  if (typeof heard !== "undefined" && Array.isArray(heard)) heard.length = 0;
  if (typeof pairBufs !== "undefined") pairBufs.clear();
  stopUiSpeech();
  uiSpeech.cache.clear();
  clearPageImgCache();
  pageBoxesMap.clear();
  pdfBoxes.clear();
  S.paras = [];
  pageCache.clear();
  clearSayWordUrl();
  clearTtsCache();
  bufCache.clear();
  if (typeof dafStop === "function") dafStop();
  if (typeof libStop === "function") libStop();
};
window.khanaOnUnlock = () => {
  renderLexicon();
  if (S.doc) {
    if ($("fileName")) $("fileName").textContent = bookName(S.doc.name);
    loadPage(S.page).catch(() => {});
  } else showRecent();
  takeOpened();
};

// One line explaining the voice engine's takes: work per stage, sections, retries and why takes were
// set aside. `elapsedSeconds` is wall time for «per section»; pass 0 where the engine idles (live reading).
function takeDiagText(profile, reasons, elapsedSeconds) {
  const [model, decoder, checks, listening] = profile;
  // (the core counts each chunk's first take and every take; the value is a count divided by 1e9)
  const chunks = Math.round((profile[4] || 0) * 1e9), takes = Math.round((profile[5] || 0) * 1e9);
  const retries = Math.max(0, takes - chunks);
  const why = Array.isArray(reasons) ? reasons : [];
  const mins = s => fa(Math.max(0, Math.round(s / 60)));
  // (only the reasons that happened; «scored but not chosen» is not a failure, so it is shown apart)
  const names = ["کوتاه", "صدای نامناسب", "گیر کردن", "بدون پایان", "رد در تولید", null, "گیر کردن در تولید", "بدون گفتار واضح", "صدای متفاوت", "ناقص", "گفتار کم‌تراکم", "سکوت طولانی", "ناقص: بی‌پایان", "ناقص: کوتاه‌تر از برآورد", null, "ناقص: بلندتر از برآورد", null, null, null, "کلمه‌ی تکراری یا جاافتاده"];
  const failed = names.map((n, i) => n && why[i] > 0 ? `${n} ${fa(why[i])}` : "").filter(Boolean);
  const per = chunks > 0 && elapsedSeconds > 0 ? ` · هر بخش حدود ${fa((elapsedSeconds / chunks).toFixed(1).replace(".", "٫"))} ثانیه` : "";
  const rate = chunks > 0 ? ` (${fa(Math.round(retries * 100 / chunks))}٪)` : "";
  let text = `مجموع کار پردازشگرها (هم‌زمان): مدل صدا ${mins(model)} دقیقه · تبدیل به صدا ${mins(decoder)} دقیقه · بررسی ${mins(checks + listening)} دقیقه (شنیدن کلمه‌ها ${fa(Math.round(listening || 0))} ثانیه)`
    + ` · بخش‌ها ${fa(chunks)}${per} · تلاش دوباره ${fa(retries)}${rate}`;
  if (failed.length) text += ` · دلیل رد: ${failed.join("، ")}`;
  if (why[5] > 0) text += ` · بهترین نمونه انتخاب شد ${fa(why[5])}`;
  if (why[17] > 0) text += ` · طول گفتار نسبت به برآورد ${fa(Math.round(why[16] / why[17]))}٪`;
  if (why[17] > 0) text += ` · تراکم گفتار ${fa(Math.round(why[18] / why[17]))}٪`;
  return text;
}

// Live reading diagnostics in Settings › reading: totals since the app started or the last «count again», refreshed
// every 3 s while the line is on screen (the engine's totals include exports run in the meantime).
let liveDiagBase = null;
async function refreshLiveDiag(reset) {
  const el = $("liveDiag");
  if (!el) return;
  try {
    const t = await (await api("/api/takestats")).json();
    // (until the first «count again», count from the app's start)
    if (reset) liveDiagBase = t;
    if (!liveDiagBase) liveDiagBase = { profile: t.profile.map(() => 0), reasons: t.reasons.map(() => 0) };
    const profile = t.profile.map((v, i) => v - (liveDiagBase.profile[i] || 0));
    const reasons = t.reasons.map((v, i) => v - (liveDiagBase.reasons[i] || 0));
    el.textContent = Math.round((profile[4] || 0) * 1e9) > 0 ? takeDiagText(profile, reasons, 0) : "از آخرین شمارش هنوز صدایی ساخته نشده است.";
  } catch (e) { /* the line keeps its last text */ }
}
if ($("liveDiagReset")) $("liveDiagReset").onclick = () => refreshLiveDiag(true);
setInterval(() => { const el = $("liveDiag"); if (el && el.offsetParent !== null) refreshLiveDiag(false); }, 3000);
