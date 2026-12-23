"use strict";
/* Ketab Khan on Android: the Mac app's reader page (app.js) unchanged, with the few differences of
   the phone. Loaded after app.js only on Android (src/app.rs adds it to the page there).

   Requests: Android's WebView answers the page's requests inside the app (the Kotlin shell hands them
   to the same Rust code as the Mac window; there is no network), but it does not pass a request's
   body on. So a body goes first through a private message channel the shell gives this page (and
   only this page: the pdf.js frame never has it), in pieces, and the request then names it. */
(function () {
  let port = null, portReady = null, ack = new Map(), seq = 0;
  portReady = new Promise(ok => {
    addEventListener("message", e => {
      // (the shell's message carries the page's own token, which the pdf.js frame cannot know)
      if (port || e.data !== "khana-port:" + TOKEN || !e.ports || e.ports.length !== 1) return;
      e.stopImmediatePropagation();
      port = e.ports[0];
      port.onmessage = m => {
        const d = String(m.data);
        if (d[0] === "A" && ack.has(d.slice(1))) { ack.get(d.slice(1)).ok(); ack.delete(d.slice(1)); }
        // (only the request it names is refused; the others go on)
        if (d[0] === "F" && ack.has(d.slice(1))) { ack.get(d.slice(1)).bad(new Error(TOO_LARGE)); ack.delete(d.slice(1)); }
      };
      ok();
    });
  });

  const TOO_LARGE = "فایل خیلی بزرگ است یا حافظه‌ی گوشی برای آن کافی نیست. برنامه‌های دیگر را ببندید و دوباره امتحان کنید.";
  const CHUNK = 3 * 1024 * 1024; // (a multiple of 3: each piece is its own base64 text)
  const b64 = blob => new Promise((ok, bad) => {
    const r = new FileReader();
    r.onload = () => ok(String(r.result).slice(String(r.result).indexOf(",") + 1));
    r.onerror = () => bad(r.error);
    r.readAsDataURL(blob);
  });

  async function sendBody(body) {
    await portReady;
    const blob = body instanceof Blob ? body : new Blob([body]);
    const id = (++seq) + "-" + Math.random().toString(36).slice(2);
    if (blob.size > 420 * 1024 * 1024) throw new Error(TOO_LARGE);
    const done = new Promise((ok, bad) => ack.set(id, { ok, bad }));
    // Install the rejection handler before asynchronous encoding can yield to the port callback.
    done.catch(() => {});
    for (let at = 0; at < blob.size && ack.has(id); at += CHUNK) port.postMessage("B" + id + ":" + await b64(blob.slice(at, at + CHUNK)));
    port.postMessage("E" + id);
    await done;
    return id;
  }

  const plain = api;
  api = async function (path, opts = {}) {
    if (opts.body == null || opts.body === "") return plain(path, opts);
    const id = await sendBody(opts.body);
    const { body, ...rest } = opts;
    return plain(path, { ...rest, headers: { ...(opts.headers || {}), "X-Khana-Body": id } });
  };

  // ---- words of the Mac
  const say = (el, from, to) => {
    if (!el) return;
    const w = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
    for (let n; (n = w.nextNode());) if (n.nodeValue.includes(from)) n.nodeValue = n.nodeValue.split(from).join(to);
    if (el.title) el.title = el.title.split(from).join(to);
  };
  document.querySelectorAll(".offline, .hint, .privacy").forEach(el => {
    say(el, "این دستگاه", "این گوشی");
    say(el, "همین دستگاه", "همین گوشی");
  });
  document.querySelectorAll(".hint").forEach(el => { if (el.querySelector("kbd")) el.hidden = true; });
  say(document.querySelector(".privacy"), "با بستن برنامه پاک می‌شوند.",
    "با بستن برنامه پاک می‌شوند. هر فایل MP3 و PDF را خودتان جایی که می‌خواهید ذخیره می‌کنید (صفحه‌ی «ذخیره» گوشی).");
  // (why a saved file can take hours: with the app behind another one, or the screen off, Android leaves it only the slow cores)
  const st = $("mp3Status");
  if (st) {
    const tip = document.createElement("p");
    tip.className = "hint";
    tip.textContent = "ساختن فایل با صفحه‌ی خاموش هم ادامه دارد. اگر سرعت مهم‌تر است، برنامه را روی صفحه نگه دارید؛ در پس‌زمینه ممکن است کندتر شود.";
    st.appendChild(tip);
  }
  // «کپی متن صفحه»: through the shell (Server.copySensitive), which marks the text as sensitive and takes it off the clipboard
  // when Android permits clipboard access
  const copyBtn = $("copy");
  if (copyBtn) copyBtn.onclick = () => {
    const text = S.paras.join("\n\n");
    if (!text) return toast("متنی برای کپی نیست.");
    api("/api/clip", { method: "POST", body: text }).then(() => toast("متن صفحه کپی شد. کتاب‌خوان پس از ۹۰ ثانیه تلاش می‌کند آن را پاک کند؛ در پس‌زمینه ممکن است متن باقی بماند."),
      () => toast("کپی نشد؛ متن را انتخاب و کپی کنید."));
  };
  // The screen guard (MainActivity.applyScreenGuard): on unless the reader switches it off here.
  const forget = $("forgetField");
  if (forget) {
    const f = document.createElement("div");
    f.className = "field";
    f.dataset.set = "safe";
    const lab = document.createElement("label");
    lab.className = "check";
    const box = document.createElement("input");
    box.type = "checkbox"; box.id = "allowShots";
    box.checked = !!(S.settings && S.settings.allowScreenshots);
    box.onchange = () => setSetting("allowScreenshots", box.checked);
    const txt = document.createElement("span");
    txt.textContent = "اجازه‌ی عکس و فیلم گرفتن از صفحه‌ی کتاب‌خوان";
    lab.append(box, txt);
    const tip = document.createElement("p");
    tip.className = "editnote";
    tip.textContent = "خاموش (پیش‌فرض، امن‌تر): هیچ برنامه‌ی دیگری نمی‌تواند از صفحه‌ی کتاب‌خوان عکس یا فیلم بگیرد و در فهرست برنامه‌های اخیر هم متن دیده نمی‌شود. خودتان هم نمی‌توانید اسکرین‌شات بگیرید؛ برای آن، این را روشن کنید.";
    f.append(lab, tip);
    forget.parentNode.insertBefore(f, forget);

    // «باز کردن با» and «هم‌رسانی» from other apps (Opened.kt): off unless the reader switches it on here. The phone itself keeps
    // this switch (not the settings, nor a backup), so it is asked each time the settings are opened.
    const share = document.createElement("div");
    share.className = "field";
    share.dataset.set = "safe";
    share.innerHTML = `<label class="check"><input type="checkbox" id="openWith" aria-describedby="openWithNote"> <span>باز کردن فایل از برنامه‌های دیگر</span></label>
      <p class="editnote" id="openWithNote">خاموش (پیش‌فرض، امن‌تر): فایل‌ها فقط از داخل خودِ کتاب‌خوان باز می‌شوند. روشن: کتاب‌خوان در فهرست «باز کردن با» و «هم‌رسانی» برنامه‌های دیگر هم می‌آید، مثلاً در برنامه‌ی فایل‌ها. بدانید: وقتی روشن است، برنامه‌های دیگر آسان‌تر می‌فهمند که کتاب‌خوان روی این گوشی نصب است، و برنامه‌ای که فایل را از آن می‌فرستید می‌تواند بفهمد که آن را با کتاب‌خوان باز کرده‌اید. اگر قفل برنامه روشن باشد، فایل تا وارد کردن رمز منتظر می‌ماند.</p>`;
    forget.parentNode.insertBefore(share, forget);
    const openWith = share.querySelector("input");
    openWith.onchange = async () => {
      const on = openWith.checked;
      try { openWith.checked = (await jpost("/api/open_with", { on })).on; }
      catch (e) { openWith.checked = !on; }
      if (openWith.checked !== on) toast("این تنظیم عوض نشد. دوباره امتحان کنید.");
    };
    new MutationObserver(() => {
      if (!$("settings").hidden) jget("/api/open_with").then(r => { openWith.checked = r.on; }, () => {});
    }).observe($("settings"), { attributes: true, attributeFilter: ["hidden"] });
    applySetTabs();
    // (the settings come after this page is built: the box follows them whenever they are applied)
    const applied = window.applySettings;
    window.applySettings = function () { applied.apply(this, arguments); box.checked = !!(S.settings && S.settings.allowScreenshots); };
  }
  const reveal = $("mp3Reveal");
  if (reveal) reveal.textContent = "فایل‌های من / ذخیره";
})();

/* The public download has no microphone permission (window.KHANA_NO_MIC, set when it is built): recording is hidden, a voice
   sample is chosen as a file. */
if (window.KHANA_NO_MIC) {
  for (const id of ["recBtn", "recTime"]) { const e = document.getElementById(id); if (e) e.hidden = true; }
  const box = document.querySelector(".myvoice");
  if (box) {
    const say = box.querySelector(".say"); if (say) say.hidden = true;
    const hint = box.querySelector(".hint"); if (hint) hint.textContent = "کتاب‌خوان می‌تواند با صدای خود شما بخواند. یک فایل صوتی کوتاه از صدای خودتان (۱۰ تا ۳۰ ثانیه، بدون سر و صدا) انتخاب کنید.";
  }
}

/* The system-bar margins belong to the Android shell: it is told the page's own bar colours
   (ground and writing) whenever the look changes («رنگ پس‌زمینه», or the device going dark), so they match. A see-through
   ground (the glass looks) is laid over the page's colour first. */
(function () {
  const rgb = s => { const m = /rgba?\(([\d.]+),\s*([\d.]+),\s*([\d.]+)(?:,\s*([\d.]+))?/.exec(s || ""); return m ? [+m[1], +m[2], +m[3], m[4] === undefined ? 1 : +m[4]] : null; };
  const hex = c => "#" + c.slice(0, 3).map(v => Math.round(v).toString(16).padStart(2, "0")).join("");
  let last = "";
  function send() {
    const barEl = document.querySelector(".bar");
    if (!barEl) return;
    const cs = getComputedStyle(barEl), page = rgb(getComputedStyle(document.body).backgroundColor) || [255, 255, 255, 1];
    let g = rgb(cs.backgroundColor) || page;
    if (g[3] < 1) g = [0, 1, 2].map(k => g[k] * g[3] + page[k] * (1 - g[3]));
    const ink = rgb(cs.color) || [0, 0, 0, 1];
    const msg = hex(g) + " " + hex(ink);
    if (msg === last) return;
    last = msg;
    api("/api/shellbar", { method: "POST", body: msg }).catch(() => { last = ""; });
  }
  let sendT;
  const later = () => { clearTimeout(sendT); sendT = setTimeout(send, 60); }; // (after the look's colours are applied; of several changes, the last)
  new MutationObserver(later).observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme", "data-dark"] });
  if (window.matchMedia) matchMedia("(prefers-color-scheme: dark)").addEventListener("change", later);
  addEventListener("load", later);
  setTimeout(send, 1500);
})();

/* Native playback owns the entire reading session, so turning the screen off never changes
   player or depends on background JavaScript timers. Only foreground highlighting is polled. */
(function () {
  const pageStop = stopReading;
  let control = Promise.resolve(), timer = null, polling = false, lastPosition = null, finishing = false, startAt = null;
  const command = (path, body = {}) => (control = control.catch(() => {}).then(() => jpost(path, body)));
  // read-together: the native player's volume (it plays the reading, not this page)
  window.setGuideVolume = v => { command('/api/read_volume', { volume: v }).catch(() => {}); };
  stopReading = function (keepPending = false) {
    pageStop(keepPending); clearTimeout(timer); lastPosition = null; reader.nativePosition = null;
    command('/api/read_stop').catch(() => {});
  };
  function highlight(pos) {
    // Keep the tapped word's pending-selection indicator visible until audio actually starts playing!
    if (pos.phase && pos.phase !== 'playing' && reader.pendingTarget) return;
    if (pos.phase === 'playing' && reader.pendingTarget && window.clearPendingStart) window.clearPendingStart();
    document.querySelectorAll('.text .sent, .text .now').forEach(w => w.classList.remove('sent', 'now'));
    document.querySelectorAll('.text p.reading').forEach(p => p.classList.remove('reading'));
    if (pos.para < 0) { reader.shownWord = null; $('caption').hidden = true; if (window.placeLineFocus) window.placeLineFocus(); if (window.clearPageLiveHighlight) window.clearPageLiveHighlight(); return; }
    const paragraph = document.querySelector(`.text p[data-i="${pos.para}"]`);
    const fraction = Math.min(0.999, Math.max(0, pos.elapsed / Math.max(0.01, pos.duration)));
    if (!paragraph) {
      if (S.view === 'page' && window.updatePageLiveHighlight) {
        window.updatePageLiveHighlight(pos.page, pos.para, pos.start, pos.end, '', fraction, -1, 0);
      }
      return;
    }
    paragraph.classList.add('reading');
    const words = [...paragraph.querySelectorAll('.w')].filter(w => +w.dataset.s >= pos.start && +w.dataset.s < pos.end);
    words.forEach(w => w.classList.add('sent'));
    showCaption(words);
    // Character-length + punctuation weighted timing (matches real spoken rhythm instead of equal time for 1-letter words!)
    let wordIdx = 0;
    if (words.length > 1) {
      const weights = words.map(w => w.textContent.length + 1.5 + (/[.!?؟،؛:,]$/.test(w.textContent) ? 3 : 0));
      const total = weights.reduce((a, b) => a + b, 0);
      let rem = fraction * total;
      wordIdx = words.length - 1;
      for (let k = 0; k < words.length; k++) { rem -= weights[k]; if (rem < 0) { wordIdx = k; break; } }
    }
    const current = words[wordIdx];
    reader.shownWord = current || null;
    if (window.placeLineFocus) window.placeLineFocus(current);
    if (current) {
      current.classList.add('now');
      if (S.view === 'text' && !reader.paused && !getSelection().toString().trim()) {
        const rect = current.getBoundingClientRect();
        const bar = document.querySelector('.bar');
        const tools = $('docTools');
        const top = (bar ? bar.getBoundingClientRect().bottom : 0) + 12;
        const bottom = (tools ? tools.getBoundingClientRect().top : window.innerHeight) - 12;
        if (bottom > top && (rect.top < top || rect.bottom > bottom)) {
          const delta = rect.top - (top + Math.max(0, bottom - top - rect.height) * 0.35);
          if (Math.abs(delta) > 4) {
            window.scrollBy({ top: delta, behavior: 'smooth' });
          }
        }
      }
    }
    if (S.view === 'page' && window.updatePageLiveHighlight) {
      window.updatePageLiveHighlight(pos.page, pos.para, pos.start, pos.end, current ? current.textContent : '', fraction, wordIdx, words.length);
    }
  }
  window.refreshPageLiveHighlight = () => { if (lastPosition && S.view === 'page') highlight(lastPosition); };
  async function poll(run, waiting = 0) {
    if (reader.run !== run || !reader.active || document.hidden || polling) return;
    polling = true;
    try {
      const pos = await jget('/api/read_status');
      if (reader.run !== run) return;
      if (!pos || !pos.active) {
        if (waiting < 15 && !lastPosition && (!pos || (!pos.error && !pos.stopReason))) { timer = setTimeout(() => poll(run, waiting + 1), 200); return; }
        const error = pos && pos.error, stopReason = pos && pos.stopReason;
        stopReading(false);
        if (error) toast(error);
        else if (stopReason) {
          toast(stopReason);
          if ($('readingState')) $('readingState').textContent = stopReason;
        }
        return;
      }
      if (!S.doc || pos.doc !== S.doc.id) { stopReading(false); return; }
      lastPosition = pos;
      reader.nativePosition = pos;
      // the sound at a new page or chapter («turnSounds»): the phone reads, so the page hears it from here
      if (S.settings && S.settings.turnSounds && pos.para >= 0 && typeof turnTone === 'function') {
        if (pageTone.doc !== S.doc) { pageTone = { doc: S.doc, page: pos.page }; if (bookChapters.doc !== S.doc.id) loadChapters().catch(() => {}); }
        else if (pos.page !== pageTone.page) {
          pageTone.page = pos.page;
          turnTone(bookChapters.doc === S.doc.id && bookChapters.list.some(c => (c.page | 0) === pos.page && c.title !== 'آغاز کتاب'));
        }
      }
      if (pos.needPicturePage && pos.needPicturePage !== window._khanaGivingPic && typeof givePicture === 'function') {
        const picPage = pos.needPicturePage;
        window._khanaGivingPic = picPage;
        givePicture(picPage, pos.doc).catch(() => {}).finally(() => {
          if (window._khanaGivingPic === picPage) window._khanaGivingPic = 0;
        });
      }
      if (window.syncNativeSleep) window.syncNativeSleep(pos);
      if (pos.page !== S.page) {
        if (translating()) {
          // Non-blocking partial fetch: switches page IMMEDIATELY as soon as ReadService starts paragraph 0
          // instead of freezing behind the voice waiting for the entire next page to translate!
          const r = await pageSoFar(pos.page);
          if (reader.run !== run) return;
          showPage(pos.page, r.paragraphs || [], !!r.done);
          if (!r.done && typeof followPage === 'function') followPage(pos.page, S.loadSeq).catch(() => {});
        } else {
          const paras = await getParas(pos.page);
          if (reader.run !== run) return;
          showPage(pos.page, paras);
        }
      } else if (translating() && pos.para >= S.paras.length) {
        // Keep translated paragraphs synced immediately with ReadService so Original Page View never lags behind!
        const r = await pageSoFar(pos.page);
        if (reader.run !== run) return;
        if (r && Array.isArray(r.paragraphs)) growPage(pos.page, r.paragraphs, !!r.done);
      }
      // (paused from here, the notification or a headset: where it stopped is kept for the next time the book is opened)
      if (pos.paused && !reader.paused && typeof rememberPlace === 'function') rememberPlace();
      reader.paused = !!pos.paused;
      if (window.setPauseReason) window.setPauseReason(pos.paused && pos.pauseReason ? pos.pauseReason : '');
      if (window.setReadingWait) window.setReadingWait(!pos.paused && pos.waitReason ? pos.waitReason : '', typeof pos.progress === 'number' ? pos.progress : -1);
      setPlayButton(); highlight(pos);
    } catch (e) { if (reader.run === run) { stopReading(false); toast(e.message); } }
    finally { polling = false; }
    if (reader.run === run && reader.active) timer = setTimeout(() => poll(run), 220);
  }
  let pageTone = { doc: null, page: 0 };
  readFrom = async function (para, offset = 0, opts = {}) {
    // (finishing: a new voice or speed: the phone ends the sentence being heard by itself, so it is not stopped here)
    const exact = finishing; finishing = false;
    const keepPending = !!opts.keepPending;
    if (exact) { pageStop(keepPending); clearTimeout(timer); lastPosition = null; reader.nativePosition = null; } else stopReading(keepPending);
    if (!S.doc) return;
    const run = reader.run, doc = S.doc, settings = { ...S.settings }, first = S.page;
    startAt = { page: first, para, start: offset, end: offset };
    pageTone = { doc: null, page: 0 };  // (where reading starts, or was moved to, is not a page turn)
    reader.active = true; reader.paused = false; setPlayButton();
    const initReason = opts.reason || 'در حال آماده‌سازی صدا…';
    if (window.setReadingWait) window.setReadingWait(initReason);
    try {
      const selectedReadAhead = ['now', 'page', 'pages', 'all'].includes(opts.readAhead) ? opts.readAhead :
        (['now', 'page', 'pages', 'all'].includes(settings.readAhead) ? settings.readAhead : 'now');
      // Full-document OCR is reserved for the legacy "all" mode. In the rolling mode, prepare
      // the starting scan and OCR later pages alongside speech generation and playback.
      let scanQueue = [];
      if (doc.engine === 'pdfjs') {
        const lengths = await jget(`/api/lengths?doc=${doc.id}&scans=1`);
        const last = settings.autoNext === false ? first : doc.pages;
        const scannedPages = [];
        for (let n = first; n <= last; n++) {
          if (lengths.letters[n - 1] < 0) scannedPages.push(n);
        }
        const beforePlayback = selectedReadAhead === "all" ? scannedPages : scannedPages.filter(n => n === first);
        for (const n of beforePlayback) {
          if (reader.run !== run) return;
          if (window.setReadingWait) window.setReadingWait(`در حال تشخیص متن صفحه‌ی ${fa(n)}…`);
          await pageReq(`/api/page?doc=${doc.id}&n=${n}&tr=false`, n, doc.id);
        }
        if (selectedReadAhead !== "all") scanQueue = scannedPages.filter(n => n > first);
      }
      const announceTitle = false;
      if (reader.run !== run) return;
      const request = { doc: doc.id, pages: doc.pages, page: first, para, start: offset, isTyped: !!doc.isTyped,
        voice: settings.voice, speed: Number(settings.speed) || 1, sentencePause: settings.sentencePause || 'normal', smoothBuffer: settings.smoothBuffer || 'normal', readAhead: selectedReadAhead, eachPage: settings.readAhead === 'page', tr: !!(doc.canTranslate && settings.translate && !doc.isFinglish),
        rev: !!settings.reversed, yeh: !!settings.persianYeh, autoNext: settings.autoNext !== false, announceEnd: !doc.isTyped, announceTitle, exact, reason: initReason };
      control = control.catch(() => {}).then(() => reader.run === run ? jpost('/api/read_start', request) : null);
      await control;
      if (reader.run === run) poll(run);
      if (scanQueue.length && reader.run === run) {
        (async () => {
          await new Promise(r => setTimeout(r, 4000));
          for (const n of scanQueue) {
            while (reader.run === run && reader.active && S.doc && S.doc.id === doc.id) {
              const curPage = (lastPosition && lastPosition.page) || first;
              const phase = lastPosition && lastPosition.phase;
              const buf = (lastPosition && Number(lastPosition.bufferedAhead)) || 0;
              const urgentNext = phase === 'loading_page' && n <= curPage + 1;
              if (urgentNext || (n <= curPage + 2 && phase === 'playing' && buf >= 6.0)) break;
              await new Promise(r => setTimeout(r, 800));
            }
            if (reader.run !== run || !reader.active || !S.doc || S.doc.id !== doc.id) return;
            try { await pageReq(`/api/page?doc=${doc.id}&n=${n}&tr=false`, n, doc.id); } catch (_) { }
            await new Promise(r => setTimeout(r, 1200));
          }
        })();
      }
    } catch (e) { if (reader.run === run) { stopReading(false); toast(e.message); } }
  };
  async function pause(paused) {
    if (paused && typeof rememberPlace === 'function') rememberPlace();
    reader.paused = paused; setPlayButton();
    try { await command('/api/read_pause', { paused }); } catch (e) { stopReading(false); toast(e.message); }
  }
  window.togglePause = () => { if (reader.active) pause(!reader.paused); };
  // previous / same / next sentence: done by the phone's reading service (the same one a headphone's next/previous button asks)
  window.skipSentence = dir => { if (reader.active) command('/api/read_skip', { dir: Math.sign(dir) }).catch(e => toast(e.message)); };
  // «back» and «forward» by the chosen step, and this paragraph again: done by the phone's reading service too (the web
  // page does not hear the sound here, so it cannot tell where N seconds ago was); a chapter is found the page's own way
  // when the PDF has its own list of chapters, as the service only knows the chapters of the printed contents
  const viaService = (dir, by) => { if (reader.active) command('/api/read_skip', { dir, by }).catch(e => toast(e.message)); };
  window.stepBack = async () => { if (skipUnit() === -3 && S.doc && S.doc.engine === 'pdfjs') return window.jumpChapter(-1); viaService(-1, 'step'); };
  window.stepFwd = async () => { if (skipUnit() === -3 && S.doc && S.doc.engine === 'pdfjs') return window.jumpChapter(1); viaService(1, 'step'); };
  window.replayParagraph = async () => viaService(0, 'again');
  $('play').onclick = () => {
    if (!S.doc || !S.paras.length) return toast('متنی برای خواندن نیست.');
    if (reader.active) pause(!reader.paused); else startReading();
  };
  $('stop').onclick = () => stopReading(false);
  restartReading = function (immediate = false, reason = '') {
    clearTimeout(restartT);
    if (!reader.active) return;
    if (reason && window.setReadingWait) window.setReadingWait(reason);
    const runRestart = async () => {
      if (!reader.active) return;
      // (1.29 deep check: before the phone reports a position, where this reading was started, not the top of the page)
      const pos = lastPosition || (startAt && startAt.page === S.page ? startAt : null), paused = reader.paused;
      if (pos && pos.para < 0) return;  // (the closing «پایان متن.»: nothing is left to read again)
      // A voice switch cuts the old model promptly and replays the current clause in the new one;
      // speed and other changes still finish the current clause cleanly.
      const switchingVoice = reason === 'در حال تعویض صدا…';
      const finish = !switchingVoice && !paused && pos && pos.para >= 0 && pos.page === S.page && pos.end > pos.start;
      finishing = !!finish;
      // Voice/speed changes invalidate old audio, but should not make the reader prepare three
      // pages again. Start the new voice at the next sentence, then let its rolling queue fill.
      await readFrom(pos && pos.para >= 0 ? pos.para : 0, pos && pos.para >= 0 ? (finish ? pos.end : pos.start) : 0,
        { reason: reason || 'در حال تنظیم سرعت…', readAhead: 'now' });
      if (paused && reader.active) await pause(true);
    };
    if (immediate) runRestart();
    else restartT = setTimeout(runRestart, 350);
  };
  document.addEventListener('visibilitychange', async () => {
    if (document.hidden) return;
    if (reader.active) { clearTimeout(timer); poll(reader.run); return; }
    // A reading the home-screen widget, the car or a headphone started while the app was away: follow it here too
    try {
      const pos = await jget('/api/read_status');
      if (window.syncNativeSleep) window.syncNativeSleep(pos);
      if (reader.active || !pos || !pos.active || !S.doc || pos.doc !== S.doc.id) return;
      const run = ++reader.run;
      reader.active = true; reader.paused = !!pos.paused; setPlayButton();
      poll(run);
    } catch (_) { }
  });
})();

(function () {
 document.documentElement.classList.add('android-reader');
 // the time left: on a phone with the page number, in the page panel (the reading bar stays one row of buttons); on a
 // tablet at the end of the reading bar's second row, beside the speed
 const wide = matchMedia('(min-width: 681px)');
 const placeBookTime = () => { const t = $('bookTime'); if (t) (wide.matches ? $('docTools') : $('pageControls')).append(t); };
 placeBookTime();
 wide.addEventListener('change', placeBookTime);
 const button = $('readingToolsBtn'); button.hidden = false;
 button.onclick = () => {
  const open = document.body.classList.toggle('reading-tools-open');
  button.setAttribute('aria-expanded', String(open));
  button.textContent = open ? 'بستن ابزارها' : 'صفحه و سرعت';
 };
})();

// Positive means the next page in the reader's writing direction. Long presses, taps and vertical scrolls stay untouched.
function bookSwipeDelta(dx, dy, elapsed, width, rtl) {
  const threshold = Math.max(56, Math.min(96, width * 0.18));
  if (![dx, dy, elapsed, width].every(Number.isFinite) || elapsed < 0 || elapsed > 700 || Math.abs(dx) < threshold || Math.abs(dx) < Math.abs(dy) * 1.6) return 0;
  return (dx > 0 ? 1 : -1) * (rtl ? 1 : -1);
}
(function () {
  const page = $('quickPage'), speed = $('quickSpeed'), content = $('mainContent');
  page.hidden = speed.hidden = false;
  $('paragraphHelp').textContent += ' برای صفحه‌ی بعد به راست و برای صفحه‌ی قبل به چپ بکشید.';
  function close() {
    document.body.classList.remove('quick-page-open', 'quick-speed-open');
    page.setAttribute('aria-expanded', 'false'); speed.setAttribute('aria-expanded', 'false');
  }
  function toggle(kind, button) {
    const open = !document.body.classList.contains(kind);
    close();
    document.body.classList.remove('reading-tools-open');
    $('readingToolsBtn').setAttribute('aria-expanded', 'false');
    $('readingToolsBtn').textContent = 'صفحه و سرعت';
    $('moreTools').open = false;
    if ($('bookTools')) $('bookTools').open = false;
    if (open) {
      document.body.classList.add(kind); button.setAttribute('aria-expanded', 'true');
      const first = kind === 'quick-page-open' ? (!$('prev').disabled ? $('prev') : !$('next').disabled ? $('next') : button) : $('slower');
      requestAnimationFrame(() => { if (document.body.classList.contains(kind)) first.focus({ preventScroll: true }); });
    }
  }
  page.onclick = () => toggle('quick-page-open', page);
  speed.onclick = () => toggle('quick-speed-open', speed);
  document.addEventListener('pointerdown', e => {
    if (!e.target.closest('#quickPage,#quickSpeed,#pageControls,#speedControls')) close();
  });
  document.addEventListener('focusin', e => { if (!e.target.closest('#docTools')) close(); });
  document.addEventListener('keydown', e => {
    if (e.key !== 'Escape') return;
    const back = document.body.classList.contains('quick-page-open') ? page : document.body.classList.contains('quick-speed-open') ? speed : null;
    if (back) {
      // Escape dismisses the picker without submitting an unfinished page number.
      if (back === page && document.activeElement === $('pageInput')) $('pageInput').value = fa(S.page);
      close();
      back.focus({ preventScroll: true });
      e.preventDefault();
      e.stopImmediatePropagation();
    }
  }, true);
  let gesture = null, suppressClickUntil = 0;
  const selectable = () => !getSelection() || getSelection().isCollapsed;
  const ready = () => S.doc && S.doc.pages > 1 && !S.editing && !document.body.classList.contains('keyboard-open') && !$('moreTools').open && !($('bookTools') && $('bookTools').open) && !document.querySelector('.panel:not([hidden])') && selectable();
  content.addEventListener('pointerdown', e => {
    gesture = null;
    if (e.pointerType !== 'touch' || !e.isPrimary || !ready() || !e.target.closest('#textView,#pageView') || e.target.closest('input,textarea,button,a,[contenteditable="true"]')) return;
    gesture = { id: e.pointerId, x: e.clientX, y: e.clientY, time: performance.now(), doc: S.doc.id, page: S.page, seq: S.loadSeq };
  }, { passive: true });
  content.addEventListener('pointermove', e => {
    if (!gesture || e.pointerId !== gesture.id) return;
    const dx = Math.abs(e.clientX - gesture.x), dy = Math.abs(e.clientY - gesture.y);
    if (dy > 12 && dy > dx || !selectable()) gesture = null;
  }, { passive: true });
  content.addEventListener('pointercancel', () => { gesture = null; }, { passive: true });
  content.addEventListener('pointerup', e => {
    const g = gesture; gesture = null;
    if (!g || e.pointerId !== g.id || !ready() || S.doc.id !== g.doc || S.page !== g.page || S.loadSeq !== g.seq) return;
    const delta = bookSwipeDelta(e.clientX - g.x, e.clientY - g.y, performance.now() - g.time, content.clientWidth, getComputedStyle(content).direction === 'rtl');
    const next = S.page + delta;
    if (!delta) return;
    suppressClickUntil = performance.now() + 500;
    e.preventDefault();
    if (next < 1 || next > S.doc.pages) return;
    close();
    loadPage(next).catch(e => toast(e.message));
    scrollTo({ top: 0, behavior: 'instant' });
  });
  content.addEventListener('click', e => {
    if (performance.now() < suppressClickUntil) { e.preventDefault(); e.stopImmediatePropagation(); }
  }, true);
  addEventListener('resize', () => { gesture = null; });
})();
