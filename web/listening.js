"use strict";
/* Two ways of listening, loaded after app.js:
   «فهرست شنیدن»: books and stories read one after another.
   «تکرار جمله»: each sentence said two to five times, with a rest after each, for someone learning Persian.
   With the list empty and the repetition off, reading goes as it does without this file. */

/* ---------------- each sentence several times ---------------- */
const repeatTimes = () => { const n = Number(S.settings && S.settings.repeatTimes) | 0; return n >= 2 && n <= 5 ? n : 1; };
// the rest after each time, in seconds; -1: as long as the sentence itself took
const repeatRest = () => { const n = Number(S.settings && S.settings.repeatPause); return n === -1 ? -1 : n >= 0 && n <= 30 ? n : 2; };
// The pieces of a page with every sentence repeated. A sentence cut at its commas is said whole each time; the sound is made once
// (speechBuffer keeps it). (again: which time this is, from 0; rest: a saying ended just before this piece)
function repeatedPieces(pieces) {
  const times = repeatTimes();
  if (times < 2) return pieces;
  const out = [];
  for (let i = 0; i < pieces.length;) {
    let k = i + 1;
    while (k < pieces.length && pieces[k].p === pieces[i].p && pieces[k].sentence === pieces[i].sentence) k++;
    for (let again = 0; again < times; again++) {
      pieces.slice(i, k).forEach((q, j) => out.push({ ...q, again, rest: j === 0, pause: again && !j ? 0.05 : q.pause }));
    }
    i = k;
  }
  return out;
}
// how long to wait before a piece of the queue: its own pause, and after a saying the rest
function pauseBefore(piece, k) {
  const before = reader.queue[k - 1];
  if (!before || !before.t1 || repeatTimes() < 2 || !(piece.rest || piece.p < 0)) return piece.pause;
  const rest = repeatRest();
  if (rest >= 0) return piece.pause + rest;
  let first = k - 1;
  while (first > 0 && !reader.queue[first].rest) first--;
  return piece.pause + Math.max(0, before.t1 - (reader.queue[first].t0 || before.t0));
}
// how many times longer the book takes (a sentence has about 60 letters)
function repeatStretch() {
  const times = repeatTimes(), rest = repeatRest();
  if (times < 2) return 1;
  return times * (rest < 0 ? 2 : 1 + rest * LETTERS_PER_SECOND * (Number(S.settings.speed) || 1) / 60);
}
for (const id of ["repeatTimes", "repeatPause"]) $(id).onchange = e => {
  setSetting(id, Number(e.target.value));
  showBookTime();
  restartReading(false, "در حال تنظیم تکرار جمله…");
};

/* ---------------- the listening list ----------------
   S.settings.playlist: [{k, n, p, h}] in the order of listening. k is the file's name for a book of the app's own shelf, or a key made
   of the name and size of the reader's own file, of which a copy is kept in the app (/api/recent_book?of=playlist: encrypted with App
   Lock, and removed by «پاک کردن همه» and by a change of the lock, like those of the recent books). n: the file's name, p: pages,
   h: heard to its end. */
const PLAYLIST_MAX = 100;
const shelfBooksByFile = new Map([...SHELF, ...FRIENDS].flatMap(([, books]) => books.map(([title, file, pages]) => [file, { title, pages }])));
const playlist = { work: Promise.resolve(), going: false };
const playlistItems = () => S.settings && Array.isArray(S.settings.playlist) ? S.settings.playlist : [];
const isShelfKey = k => shelfBooksByFile.has(k);
const playlistName = x => isShelfKey(x.k) ? shelfBooksByFile.get(x.k).title : bookName(x.n || "کتاب");
function fileKey(file) {
  const s = `${file.name}|${file.size}`;
  let h = 0x811c9dc5;
  for (let i = 0; i < s.length; i++) { h ^= s.charCodeAt(i); h = Math.imul(h, 0x01000193) >>> 0; }
  return "b" + h.toString(36);
}
// called by openFile for a book just opened: what it is called in the list, and its file, should it be put there
function playlistKnow(d, file, images, key) {
  if (images || isImage(file)) return;
  const own = [...shelfBooksByFile].find(([, b]) => d.name === b.title + ".pdf" && d.pages === b.pages);
  d.listKey = key || (own ? own[0] : fileKey(file));
  if (!isShelfKey(d.listKey)) d.listFile = file;
  const item = playlistItems().find(x => x.k === d.listKey);
  if (item && !isShelfKey(item.k) && item.p !== d.pages) { item.p = d.pages; keepSettings(); }
}
function savePlaylist() { keepSettings(); syncPlaylist(); }
// (the copies are made and removed one after another)
const playlistLater = work => playlist.work = playlist.work.catch(() => {}).then(work);
const keepPlaylistCopies = () => playlistLater(() => jpost("/api/recent_keep?of=playlist", { keep: playlistItems().map(x => x.k).filter(k => !isShelfKey(k)) })).catch(() => {});
// true: it is in the list now
async function addToPlaylist(key, file, pages) {
  const there = () => playlistItems().some(x => x.k === key);
  if (there()) { toast("این کتاب از قبل در فهرست هست."); return false; }
  const full = () => playlistItems().length >= PLAYLIST_MAX;
  const noRoom = () => { toast(`در فهرست برای ${fa(PLAYLIST_MAX)} کتاب جا هست. اول یکی را بردارید.`); return false; };
  if (full()) return noRoom();
  const item = { k: key };
  if (!isShelfKey(key)) {
    if (file.size > RECENT_MAX_BYTES) { toast(`«${bookName(file.name)}» بزرگ‌تر از ۱۰۰ مگابایت است و در فهرست جا نمی‌شود.`); return false; }
    const ext = (/\.[A-Za-z0-9]{1,6}$/.exec(file.name) || [""])[0];
    item.n = file.name.replace(/\p{Cc}/gu, " ");
    if (item.n.length > 150) item.n = item.n.slice(0, 150 - ext.length) + ext;
    if (pages > 0) item.p = pages;
    try { await playlistLater(async () => api(`/api/recent_book?of=playlist&key=${key}`, { method: "POST", body: await file.arrayBuffer() })); }
    catch (e) { toast(errorText(e, "این کتاب به فهرست اضافه نشد.")); return false; }
    if (there()) return true;
    if (full()) { keepPlaylistCopies(); return noRoom(); }
  }
  S.settings.playlist = [...playlistItems(), item];
  savePlaylist();
  return true;
}
function removeFromPlaylist(key) {
  S.settings.playlist = playlistItems().filter(x => x.k !== key);
  savePlaylist();
  if (!isShelfKey(key)) keepPlaylistCopies();
}
// the reader's own files whose copy is gone (the app lock was turned on, off or changed) are taken out, and that is said
async function checkPlaylistCopies() {
  if (!playlistItems().some(x => !isShelfKey(x.k))) return;
  try {
    const have = new Set((await playlistLater(() => jget("/api/recent?of=playlist"))).keys || []);
    const left = playlistItems().filter(x => isShelfKey(x.k) || have.has(x.k)), gone = playlistItems().length - left.length;
    if (!gone) return;
    S.settings.playlist = left;
    savePlaylist();
    toast(`${fa(gone)} فایل از فهرست شنیدن برداشته شد، چون نسخه‌اش دیگر در برنامه نیست. اگر می‌خواهید، دوباره اضافه کنید.`);
  } catch (_) { /* (locked meanwhile) */ }
}

/* ---- one book of the list, opened and read ---- */
// true: it is being read. handover: the book before it has just ended by itself (Android: the reading service waits for this one)
async function readFromPlaylist(key, handover = false) {
  const item = playlistItems().find(x => x.k === key);
  if (!item || S.opening) return false;
  let file;
  setOpening(true);
  try {
    const res = await api(isShelfKey(key) ? "/books/" + key : `/api/recent_book?of=playlist&key=${key}`);
    const shelfMeta = isShelfKey(key) ? shelfBooksByFile.get(key) : null;
    file = new File([await res.blob()], shelfMeta ? shelfMeta.title + ".pdf" : (item.n || "فایل"));
  } catch (e) {
    toast(`«${playlistName(item)}» باز نشد.`);
    return false;
  } finally { setOpening(false); }
  const again = !!item.h, before = S.doc;
  await openFile(file, null, { key, handover, play: true, fromStart: again });
  const ok = S.doc !== before && !!S.doc && S.doc.listKey === key && reader.active;
  if (ok && again) { delete item.h; keepSettings(); }
  syncPlaylist();
  return ok;
}
// The book `d` was read to its end: if it is in the list, the next one begins. One that does not open, or has nothing to read, is
// passed over. false: nothing more is read.
async function playlistGoesOn(d) {
  if (playlist.going || !d || !playlistItems().some(x => x.k === d.listKey)) return false;
  playlist.going = true;
  const sleepEnd = sleepTimer.end;
  let at = d.listKey, shown = d;
  try {
    const curItem = playlistItems().find(x => x.k === at);
    if (curItem) curItem.h = true;
    savePlaylist();
    if (S.settings.autoNext === false) return false;
    if (sleepTimer.untilPage) clearSleep();   // (a chapter of the book before)
    for (;;) {
      const list = playlistItems(), next = list[list.findIndex(x => x.k === at) + 1];
      if (!list.some(x => x.k === at)) return false;
      if (!next) { toast("همه‌ی کتاب‌های فهرست شنیدن خوانده شد."); return false; }
      if (S.opening || S.doc !== shown) return false;   // (the reader has opened or closed a book meanwhile)
      if (await readFromPlaylist(next.k, true)) {
        // (the sleep timer ran out between the two books)
        if (sleepEnd && !nativeSleep() && !sleepTimer.end && Date.now() >= sleepEnd && !reader.paused) {
          actx.suspend(); reader.paused = true; window.setPauseReason(SLEEP_REASON); setPlayButton();
        }
        return true;
      }
      at = next.k;
      // (it was opened, but there is nothing in it to read)
      if (S.doc && S.doc.listKey === next.k) shown = S.doc;
    }
  } finally { playlist.going = false; }
}
// where «خواندن فهرست» begins: the open book if it is in the list, or the first not heard yet
function playlistStartKey() {
  const list = playlistItems(), left = list.filter(x => !x.h);
  return (left.find(x => S.doc && x.k === S.doc.listKey) || left[0] || list[0] || {}).k;
}
async function startPlaylist() {
  if (S.opening) return toast(WAIT_FOR_FILE);
  const key = playlistStartKey();
  if (!key) return;
  ensureAudio();
  if (playlistItems().every(x => x.h)) { for (const x of playlistItems()) delete x.h; keepSettings(); if (S.doc && S.doc.listKey === key) { playlistPanelOff(); return readFromTheStart(S.doc, { play: true }); } }
  openPlaylistItem(key);
}
function openPlaylistItem(key) {
  if (S.opening) return toast(WAIT_FOR_FILE);
  ensureAudio();
  playlistPanelOff();
  if (S.doc && S.doc.listKey === key) {
    if (reader.active) { if (reader.paused) $("play").click(); return; }
    if (S.paras.length && !(playlistItems().find(x => x.k === key)?.h)) return startReading();
  }
  return readFromPlaylist(key);
}
const playlistPanelOff = () => { $("playlistPanel").hidden = true; if (window.khanaCloseShelf) window.khanaCloseShelf(); };

/* ---- the window ---- */
const PLAYLIST_ICONS = { up: "M12 19V5.5M6 11l6-6 6 6", down: "M12 5v13.5M6 13l6 6 6-6", del: "M7 7l10 10M17 7 7 17" };
function playlistButton(what, name, onclick) {
  const b = document.createElement("button");
  b.type = "button"; b.className = "playlist-act"; b.dataset.act = what;
  b.setAttribute("aria-label", name); b.title = name;
  b.innerHTML = `<svg viewBox="0 0 24 24" aria-hidden="true" focusable="false"><path d="${PLAYLIST_ICONS[what]}" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/></svg>`;
  b.onclick = onclick;
  return b;
}
function movePlaylistItem(key, way) {
  const list = [...playlistItems()], i = list.findIndex(x => x.k === key), to = i + way;
  if (i < 0 || to < 0 || to >= list.length) return;
  [list[i], list[to]] = [list[to], list[i]];
  S.settings.playlist = list;
  savePlaylist();
  // (the keyboard stays with the book that was moved)
  const row = $("playlistItems").children[to], b = row.querySelector(`[data-act=${way < 0 ? "up" : "down"}]`);
  (b.disabled ? row.querySelector(`[data-act=${way < 0 ? "down" : "up"}]`) : b).focus();
  announce(`${playlistName(list[to])}، شماره‌ی ${fa(to + 1)} از ${fa(list.length)}`);
}
function drawPlaylist() {
  const list = playlistItems(), ol = $("playlistItems");
  ol.replaceChildren(...list.map((x, i) => {
    const li = document.createElement("li"), name = playlistName(x);
    const open = document.createElement("button"), title = document.createElement("span"), more = document.createElement("span");
    const here = !!S.doc && S.doc.listKey === x.k, pages = isShelfKey(x.k) ? shelfBooksByFile.get(x.k).pages : x.p | 0;
    open.type = "button"; open.className = "playlist-open";
    title.className = "playlist-name"; title.textContent = `${fa(i + 1)}. ${name}`;
    more.className = "playlist-more";
    more.textContent = [pages ? `${fa(pages)} صفحه` : "فایل خودتان", here ? "باز است" : "", x.h ? "تا آخر شنیده شد" : ""].filter(Boolean).join(" · ");
    open.append(title, more);
    open.setAttribute("aria-label", `خواندن «${name}»، شماره‌ی ${fa(i + 1)}، ${more.textContent.replaceAll(" · ", "، ")}`);
    if (here) open.setAttribute("aria-current", "true");
    open.onclick = () => openPlaylistItem(x.k);
    const up = playlistButton("up", `بالاتر بردن «${name}»`, () => movePlaylistItem(x.k, -1)); up.disabled = i === 0;
    const down = playlistButton("down", `پایین‌تر بردن «${name}»`, () => movePlaylistItem(x.k, 1)); down.disabled = i === list.length - 1;
    const del = playlistButton("del", `برداشتن «${name}» از فهرست`, () => {
      removeFromPlaylist(x.k);
      announce(`«${name}» از فهرست برداشته شد.`);
      const row = ol.children[Math.min(i, ol.children.length - 1)];
      (row ? row.querySelector("[data-act=del]") : $("playlistFiles")).focus();
    });
    li.append(open, up, down, del);
    return li;
  }));
  ol.hidden = !list.length;
  $("playlistEmpty").hidden = !!list.length;
  $("playlistClear").hidden = !list.length;
  $("playlistStart").hidden = !list.length;
  $("playlistStart").textContent = list.every(x => x.h) ? "خواندن دوباره‌ی فهرست" : list.some(x => x.h) ? "ادامه‌ی فهرست" : "خواندن فهرست";
  $("playlistStill").hidden = S.settings.autoNext !== false;
  $("playlistPutOpen").hidden = !canPutOpenBook();
  for (const box of $("playlistShelfBooks").querySelectorAll("input")) box.checked = list.some(x => x.k === box.value);
}
const canPutOpenBook = () => !!(S.doc && S.doc.listKey && !playlistItems().some(x => x.k === S.doc.listKey));
function syncPlaylist() {
  if (!S.settings) return;
  const n = playlistItems().length;
  $("playlistPut").hidden = !canPutOpenBook();
  $("playlistOpen2").hidden = !n;
  $("playlistOpen2").querySelector("span").textContent = `فهرست شنیدن (${fa(n)} کتاب)`;
  if (!$("playlistPanel").hidden) drawPlaylist();
}
function openPlaylist() {
  const shelf = $("playlistShelfBooks");
  if (!shelf.children.length) for (const [file, b] of shelfBooksByFile) {
    const label = document.createElement("label"), box = document.createElement("input"), text = document.createElement("span");
    label.className = "check"; box.type = "checkbox"; box.value = file;
    text.textContent = `${b.title} (${fa(b.pages)} صفحه)`;
    label.append(box, text);
    box.onchange = async () => {
      if (box.checked) { if (await addToPlaylist(file)) announce(`«${b.title}» به فهرست اضافه شد.`); }
      else { removeFromPlaylist(file); announce(`«${b.title}» از فهرست برداشته شد.`); }
      box.checked = playlistItems().some(x => x.k === file);
    };
    shelf.append(label);
  }
  $("moreTools").open = false; $("bookTools").open = false;
  openPanel("playlistPanel");
  drawPlaylist();
  checkPlaylistCopies();
}
for (const id of ["playlistBtn", "playlistOpen2", "shelfPlaylist"]) $(id).onclick = openPlaylist;
async function putOpenBook() {
  const d = S.doc;
  if (!d || !d.listKey) return toast("اول یک کتاب را باز کنید.");
  if (await addToPlaylist(d.listKey, d.listFile, d.pages)) toast(`«${bookName(d.name)}» به فهرست شنیدن اضافه شد.`);
}
$("playlistPut").onclick = () => { $("bookTools").open = false; putOpenBook(); };
$("playlistPutOpen").onclick = async () => { await putOpenBook(); if ($("playlistPutOpen").hidden) $("playlistFiles").focus(); };
$("playlistStart").onclick = startPlaylist;
$("playlistFiles").onclick = () => $("playlistInput").click();
$("playlistInput").onchange = async e => {
  const files = [...e.target.files];
  e.target.value = "";
  let added = 0;
  for (const file of files) {
    // (the phone's own chooser shows every kind of file)
    if (!/\.(pdf|docx?|pptx|epub|rtf|odt|txt|md|html?|fb2)$/i.test(file.name)) { toast(`«${shownName(file.name)}» کتاب یا متن نیست و اضافه نشد.`); continue; }
    try { await verifyFileMagic(file); } catch (err) { toast(errorText(err)); continue; }
    if (await addToPlaylist(fileKey(file), file)) added++;
  }
  if (added) toast(`${fa(added)} فایل به فهرست شنیدن اضافه شد.`);
};
$("playlistClear").onclick = async () => {
  if (!await askConfirm("فهرست شنیدن خالی شود؟ فایل‌های اصلی شما پاک نمی‌شوند.")) return;
  S.settings.playlist = [];
  savePlaylist(); keepPlaylistCopies();
  $("playlistFiles").focus();
};

/* ---- with the rest of the page ---- */
document.querySelectorAll("#playlistPanel .phone-only").forEach(el => { el.hidden = !/Android/i.test(navigator.userAgent); });
{
  const settings = applySettings, chrome = syncChrome, lock = window.khanaOnLock, unlock = window.khanaOnUnlock;
  applySettings = function () {
    settings.apply(this, arguments);
    $("repeatTimes").value = String(repeatTimes());
    $("repeatPause").value = String(repeatRest());
    if (!$("repeatPause").value) $("repeatPause").value = "2";
    $("repeatPauseRow").hidden = repeatTimes() < 2;
    syncPlaylist();
  };
  syncChrome = function () { chrome.apply(this, arguments); syncPlaylist(); };
  // (nothing of the list stays in the page under the lock screen)
  window.khanaOnLock = () => { lock(); $("playlistPanel").hidden = true; $("playlistItems").replaceChildren(); };
  window.khanaOnUnlock = () => { unlock(); syncPlaylist(); };
}
