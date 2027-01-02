"use strict";
/* The screen tests: run inside the real page (tests/screens/run.swift in the Mac's own web engine, tests/screens/android.py in the
   Android app), against the real core. No library and nothing downloaded.

   `tap` presses the way a finger does: the point where the button is drawn must belong to the button. So a button that is covered,
   off the screen, of no size or switched off fails here, though a script could still «click» it.

   runScreenTests({ only, exact, reading, list, patience }) answers [{ name, ok, detail, ms }] (list: only their names). */
window.runScreenTests = async function (options = {}) {
  const el = id => document.getElementById(id);
  const wait = ms => new Promise(r => setTimeout(r, ms));
  const check = (ok, what) => { if (!ok) throw new Error(what); };
  const same = (a, b, what) => check(a === b, `${what}: ${JSON.stringify(a)}, expected ${JSON.stringify(b)}`);
  // (long, for a slow or busy computer: a test that passes never waits for it)
  const PATIENCE = options.patience || 30000;
  async function until(test, what, ms = PATIENCE) {
    for (const end = Date.now() + ms; ;) {
      let r; try { r = await test(); } catch (e) { r = false; }
      if (r) return r;
      if (Date.now() > end) throw new Error("not within " + ms / 1000 + " s: " + what);
      await wait(40);
    }
  }
  const nameOf = e => (e.id ? "#" + e.id : e.tagName.toLowerCase() + (e.className && e.className.baseVal === undefined ? "." + e.className : "")) + " «" + (e.getAttribute("aria-label") || e.textContent || "").trim().slice(0, 30) + "»";
  // (what lies in a closed menu still has a place of its own in WebKit: checkVisibility knows better)
  const shown = e => !!e && e.getClientRects().length > 0 && getComputedStyle(e).visibility !== "hidden" && (!e.checkVisibility || e.checkVisibility());
  function reach(e) {
    if (!shown(e)) return "not shown";
    const r = e.getBoundingClientRect();
    if (r.width < 4 || r.height < 4) return `too small (${Math.round(r.width)}×${Math.round(r.height)})`;
    const x = r.left + r.width / 2, y = r.top + r.height / 2;
    if (x < 0 || y < 0 || x >= innerWidth || y >= innerHeight) return `off the screen (${Math.round(x)},${Math.round(y)} of ${innerWidth}×${innerHeight})`;
    const hit = document.elementFromPoint(x, y);
    if (hit && (e.contains(hit) || hit.contains(e) && hit.tagName === "LABEL" || e.labels && [...e.labels].some(l => l.contains(hit)))) return "";
    return "covered by " + (hit ? nameOf(hit) : "nothing");
  }
  async function tap(e, what) {
    if (typeof e === "string") { what = what || e; e = el(e); }
    check(e, "missing: " + what);
    // (a message over a button goes by itself after some seconds; touched, it may open what it speaks of)
    if (reach(e).startsWith("covered by #toast")) el("toast").hidden = true;
    if (reach(e)) { e.scrollIntoView({ block: "center", inline: "center" }); await wait(60); }
    let why = reach(e);
    // (a window or a menu may still be moving into its place)
    for (let k = 0; why && k < 25; k++) { if (why.startsWith("covered by #toast")) el("toast").hidden = true; await wait(60); why = reach(e); }
    check(!why, nameOf(e) + ": " + why);
    check(!e.disabled, nameOf(e) + " is switched off");
    const r = e.getBoundingClientRect(), at = { bubbles: true, cancelable: true, composed: true, clientX: r.left + r.width / 2, clientY: r.top + r.height / 2, pointerId: 1, isPrimary: true, pointerType: "touch" };
    e.dispatchEvent(new PointerEvent("pointerdown", at)); e.dispatchEvent(new PointerEvent("pointerup", at));
    e.click();
    await wait(50);
  }
  // what is in the panel over the reading bar: opened first, by «بیشتر»
  async function dock(id) { if (!shown(el(id))) await tap("dockMore"); await until(() => shown(el(id)), id + " in the panel"); }
  const key = (k, more = {}) => document.body.dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true, cancelable: true, ...more }));
  const type = (id, text, ev = "input") => { el(id).value = text; el(id).dispatchEvent(new Event(ev, { bubbles: true })); };
  const phone = document.documentElement.classList.contains("android-reader");
  const errors = window.__errors = window.__errors || [];

  // everything shut, no book, nothing said
  async function home() {
    if (reader.active) stopReading();
    for (let k = 0; k < 6 && khanaBack(); k++) await wait(20);
    document.querySelectorAll(".confirm-back").forEach(c => c.remove());
    if (S.editing) el("editBtn").click();
    if (S.doc) closeCurrentDoc(true);
    await until(() => !S.doc && shown(el("welcome")), "the first page");
    scrollTo(0, 0);
  }
  const PARA = "پیرمرد کنار جوی آب نشسته بود و به صدای باد گوش می‌داد. باران که بند آمد، بچه‌ها بیرون دویدند. کتابخانه‌ی شهر ساختمانی قدیمی دارد.";
  async function book(pages = 5) {
    await home();
    await setSetting("autoPlay", false);
    // (each time another book: a known one, by its name and size, opens where it was left, with its bookmarks)
    const mine = Date.now(), t = ["کتاب شماره‌ی " + mine + "."]; for (let n = 1; n <= pages * 12; n++) t.push(`بند ${n}. ` + PARA);
    t[15] += " نشانی‌ویژه اینجاست.";
    await openFile(new File([t.join("\n\n")], `آزمایش ${mine}.txt`, { type: "text/plain" }));
    await until(() => S.doc && S.doc.pages >= 3 && S.paras.length && shown(el("textView")), "a book of three pages or more");
    await until(() => !el("play").disabled, "the play button");
    // (the page's number is set a moment before its buttons are drawn)
    await until(() => el("prev").disabled === (S.page <= 1) && latinDigits(el("pageInput").value) === String(S.page), "the page's buttons");
  }
  async function menu(id) { if (!el(id).open) { await tap(el(id).querySelector("summary")); await until(() => el(id).open, id + " opens"); } }
  async function shut(panel) { await tap(el(panel).querySelector("[data-close]")); await until(() => el(panel).hidden, panel + " shuts"); }
  // how much larger the phone itself makes the letters (its text size)
  function letters() { const x = document.createElement("span"); x.style.cssText = "position:absolute;font-size:20px"; document.body.append(x); const n = parseFloat(getComputedStyle(x).fontSize) / 20; x.remove(); return n; }
  function fits(e, what) {
    const r = e.getBoundingClientRect();
    check(r.width > 40 && r.left >= -1 && r.right <= innerWidth + 1 && r.top < innerHeight && r.bottom > 0, `${what} does not fit the screen: ${[r.left, r.top, r.right, r.bottom].map(Math.round)} of ${innerWidth}×${innerHeight}`);
  }
  // something to see in it: words, a picture, or one made by its style (the shelf's button lies over the shelf in the big picture)
  function showsSomething(b) {
    if (b.innerText.trim() || b.id === "shelfSpot") return true;
    return [b, ...b.querySelectorAll("*")].some(x => {
      if (!shown(x)) return false;
      const r = x.getBoundingClientRect(), c = getComputedStyle(x);
      if (/^(svg|img|canvas)$/i.test(x.tagName) || /url\(/.test(c.backgroundImage) || (c.maskImage || c.webkitMaskImage || "none") !== "none") return r.width >= 5 && r.height >= 5;
      return ["::before", "::after"].some(p => !/^(none|normal|""|)$/.test(getComputedStyle(x, p).content));
    });
  }
  // each button that can be seen: a name to be said, a size, an icon that is drawn
  function whole(where) {
    const bad = [];
    for (const b of where.querySelectorAll("button, summary, [role=button]")) {
      if (!shown(b) || b.closest("[inert]") || b.classList.contains("sr-only")) continue;   // (sr-only: for a screen reader alone)
      const said = (b.getAttribute("aria-label") || b.textContent || b.title || "").trim(), r = b.getBoundingClientRect();
      if (!said) bad.push(nameOf(b) + " has no name");
      if (r.width < 20 || r.height < 20) bad.push(nameOf(b) + ` is ${Math.round(r.width)}×${Math.round(r.height)}`);
      if (!showsSomething(b)) bad.push(nameOf(b) + " shows nothing");
      const pics = [...b.querySelectorAll("svg, img")].filter(p => getComputedStyle(p).display !== "none" && !p.closest("[hidden]"));
      for (const p of pics) { const q = p.getBoundingClientRect(); if (q.width < 5 || q.height < 5) bad.push(nameOf(b) + " has an icon of no size"); else if (p.tagName === "IMG" && p.complete && !p.naturalWidth) bad.push(nameOf(b) + " has a broken picture"); }
    }
    check(!bad.length, bad.slice(0, 8).join("; "));
  }
  function noSideScroll(what) { const w = document.documentElement.scrollWidth; check(w <= innerWidth + 1, `${what}: the page is ${w} wide on a screen of ${innerWidth}`); }

  /* easy to see and to press: the colour of each writing against every ground it lies on (WCAG 2: 4.5, large writing 3), its size,
     the room between its lines, its direction, and a fingertip's size (44) and a Persian name for whatever is pressed */
  const paint = document.createElement("canvas").getContext("2d", { willReadFrequently: true });
  const rgba = c => { paint.clearRect(0, 0, 1, 1); paint.fillStyle = c; paint.fillRect(0, 0, 1, 1); const d = paint.getImageData(0, 0, 1, 1).data; return [d[0], d[1], d[2], d[3] / 255]; };
  const over = (a, b) => [0, 1, 2].map(i => a[i] * a[3] + b[i] * (1 - a[3])).concat(1);
  const light = c => { const f = v => (v /= 255) <= .03928 ? v / 12.92 : ((v + .055) / 1.055) ** 2.4; return .2126 * f(c[0]) + .7152 * f(c[1]) + .0722 * f(c[2]); };
  const ratio = (a, b) => { const [x, y] = [light(a), light(b)].sort((p, q) => q - p); return (x + .05) / (y + .05); };
  function grounds(e) {   // (a gradient has several; over a picture: not known)
    const layers = [];
    for (let n = e; n; n = n.parentElement) {
      const s = getComputedStyle(n), c = rgba(s.backgroundColor), image = n.tagName === "SELECT" ? "" : s.backgroundImage;   // (a list's arrow is drawn with one)
      if (image.includes("url(")) return null;
      const g = image.includes("gradient") ? (image.match(/(rgba?|color|oklch|oklab|hsla?)\([^()]*\)|#[0-9a-f]{3,8}/gi) || []).map(rgba).filter(x => x[3] > 0) : [];
      if (g.length) { layers.push(g); if (g.every(x => x[3] === 1)) break; }
      if (c[3] > 0) layers.push([c]);
      if (c[3] === 1) break;
    }
    const dark = getComputedStyle(document.documentElement).colorScheme.includes("dark");
    let all = [dark ? rgba(getComputedStyle(document.body).backgroundColor) : [255, 255, 255, 1]];
    for (const l of layers.reverse()) all = l.flatMap(a => all.map(b => over(a, b))).slice(0, 24);
    return all;
  }
  function hardToRead(root) {
    const bad = [];
    for (const e of root.querySelectorAll("*")) {
      if (![...e.childNodes].some(n => n.nodeType === 3 && n.textContent.trim()) || !shown(e) || e.closest(".sr-only, [aria-hidden=true]:not(.scale), option, svg, .jump-art, :disabled, [aria-disabled=true], .confirm-back")) continue;
      const s = getComputedStyle(e), px = parseFloat(s.fontSize), g = grounds(e), words = e.textContent.trim();
      if (px < 13 - .01) bad.push(`${nameOf(e)} is ${px}px`);
      if (/[آ-ی]{3}/.test(words) && s.direction !== "rtl") bad.push(nameOf(e) + " is not written from the right");
      const line = parseFloat(s.lineHeight);
      // (under 1.59: a line of 1.6 times 13.33px is rounded to a hair under 1.6, as on GitHub's Mac)
      if (words.length > 60 && e.getBoundingClientRect().height > line * 1.5 && line / px < 1.59) bad.push(`${nameOf(e)} has lines ${(line / px).toFixed(2)} apart`);
      if (!g) continue;
      let seen = 1; for (let n = e; n; n = n.parentElement) seen *= +getComputedStyle(n).opacity;
      if (seen < .05) continue;
      const ink = rgba(s.color); ink[3] *= seen;
      const r = Math.min(...g.map(b => ratio(over(ink, b), b))), need = px >= 24 || px >= 18.66 && +s.fontWeight >= 700 ? 3 : 4.5;
      if (r < need) bad.push(`${nameOf(e)} stands out only ${r.toFixed(2)} (${need} is needed)`);
    }
    return bad;
  }
  // (a message is empty until there is something to say: each gets a word for the moment, or nobody would see that it is too faint)
  function hardToReadWithMessages(root) {
    const empty = [...root.querySelectorAll("[role=alert], [role=status], [aria-live], .rec")].filter(e => !e.textContent.trim() && !e.children.length), were = empty.map(e => e.hidden);
    empty.forEach(e => { e.textContent = "پیام آزمایشی"; e.hidden = false; });
    try { return hardToRead(root); } finally { empty.forEach((e, i) => { e.textContent = ""; e.hidden = were[i]; }); }
  }
  function hardToPress(root) {
    const bad = [];
    for (const e of root.querySelectorAll("button, a[href], input:not([type=hidden], [type=file]), select, textarea, summary, [role=button], [role=radio], [role=tab], [role=slider]")) {
      // (the small board on the picture: the button under the picture opens the same)
      if (!shown(e) || e.closest("[inert], .confirm-back") || e.classList.contains("sr-only") || e.id === "boardBio") continue;
      // (a box to tick is as big as its line of words; on the shelf a computer's mouse finds a thinner spine too)
      const label = e.matches("[type=checkbox], [type=radio]") && e.labels && e.labels[0], r = (label || e).getBoundingClientRect(), least = e.matches(".shelf-book") && innerWidth > 640 && !matchMedia("(pointer: coarse)").matches ? 24 : 44;
      if (r.width < least - .5 || r.height < least - .5) bad.push(`${nameOf(e)} is ${Math.round(r.width)}×${Math.round(r.height)}`);
      const by = (e.getAttribute("aria-labelledby") || "").split(" ").map(i => el(i) ? el(i).textContent : "").join(" ").trim(), c = e.cloneNode(true);
      c.querySelectorAll("[aria-hidden=true], svg, option").forEach(x => x.remove());
      const name = (by || e.getAttribute("aria-label") || (e.labels ? [...e.labels].map(l => l.textContent).join(" ") : "") || c.textContent || "").trim();
      if (!/[آ-ی]|^[۰-۹0-9٪%+−\-,.×\s]+$|^[A-Z0-9 ()]+$/.test(name)) bad.push(`${e.outerHTML.slice(0, 60)} has no Persian name: «${name.slice(0, 30)}»`);
    }
    return bad;
  }
  // every window, with whatever opens in it open; then the shelf; then a book
  const still = new CSSStyleSheet(); still.replaceSync("*, *::before, *::after { transition: none !important; }");   // (a colour on its way to another is not measured)
  async function everyScreen(look) {
    document.adoptedStyleSheets = [still];
    const bad = new Set(), add = (where, l) => l.forEach(x => bad.add(where + ": " + x));
    await home(); add("first page", look(document.body));
    for (const p of document.querySelectorAll(".panel[id]")) {
      if (p.id === "pairsPanel") el("pairsBtn").click(); else openPanel(p.id);   // (its words are chosen when its button is pressed)
      await wait(20);
      if (p.hidden) continue;
      const shut = [...p.querySelectorAll("details:not([open])")]; shut.forEach(d => { d.open = true; });
      for (const t of p.id === "settings" ? el("setTabs").querySelectorAll("button") : [null]) { if (t) t.click(); add(p.id + (t ? "/" + t.dataset.tab : ""), look(p)); }
      shut.forEach(d => { d.open = false; });
      p.hidden = true; await wait(0);
    }
    el("shelfOpen2").click(); await until(() => !el("shelfView").hidden, "the shelf"); add("shelf", look(el("shelfView"))); el("shelfClose").click();
    return bad;
  }

  const T = [];
  const test = (name, run) => T.push([name, run]);

  /* ---------------- the first page ---------------- */
  test("the first page shows, with its buttons and pictures", async () => {
    await home();
    for (const id of ["welcomeOpen", "typeBtn2", "shelfSpot", "boardBio"]) check(shown(el(id)), id + " is not shown");
    check(/^\d+\.\d+/.test(latinDigits(el("aboutVersion").textContent)), "no version: " + el("aboutVersion").textContent);
    whole(document.body); noSideScroll("first page");
    const broken = [...document.images].filter(i => shown(i) && i.complete && !i.naturalWidth).map(nameOf);
    same(broken.join(), "", "broken pictures");
  });
  for (const [button, panel, inMenu] of [["aboutBtn", "aboutPanel"], ["settingsBtn", "settings", "moreTools"], ["helpBtn", "helpPanel", "moreTools"], ["typeBtn", "typePanel", "moreTools"],
    ["visionBtn", "visionPanel", "moreTools"], ["togetherBtn", "togetherPanel", "moreTools"], ["pairsBtn", "pairsPanel", "moreTools"], ["libBtn", "libPanel", "moreTools"], ["playlistBtn", "playlistPanel", "moreTools"],
    ["voiceMeterBtn", "voiceMeterPanel", "moreTools"], ["typeBtn2", "typePanel"], ["welcomeHelp", "helpPanel"]])
    test(`«${button}» opens its window and the window shuts`, async () => {
      await home();
      if (inMenu) await menu(inMenu);
      if (el(button).hidden) return "not on this device";
      await tap(button);
      await until(() => !el(panel).hidden, panel + " opens");
      fits(el(panel).firstElementChild, panel); whole(el(panel));
      check(!reach(el(panel).querySelector("[data-close]")), "the close button: " + reach(el(panel).querySelector("[data-close]")));
      await shut(panel);
      // (and the page under it can be used again)
      await menu("moreTools"); khanaBack();
    });
  test("the about window gives the address to write to", async () => {
    await home(); await tap("aboutBtn"); await until(() => !el("aboutPanel").hidden, "the window");
    same(el("contactMail").textContent, "Resistance2026@protonmail.com", "the address");
    // (the clipboard of whoever runs the tests is left alone; a phone's own shell takes the address itself)
    let copied = null;
    const stand = { value: { writeText: async t => { copied = t; } }, configurable: true };
    Object.defineProperty(navigator, "clipboard", stand);
    try {
      el("toast").textContent = ""; await tap("contactCopy");
      await until(() => el("toast").textContent.includes("نشانی ایمیل کپی شد"), "that the address is copied is said");
      check(copied === null || copied === "Resistance2026@protonmail.com", "copied: " + copied);
      same(el("contactChannel").textContent, "https://t.me/ketabkhan2027", "the channel");
      el("toast").textContent = ""; await tap("channelCopy");
      await until(() => el("toast").textContent.includes("نشانی کانال کپی شد"), "that the channel's address is copied is said");
      check(copied === null || copied === "https://t.me/ketabkhan2027", "copied: " + copied);
    } finally { delete navigator.clipboard; }
    // (a number and an address are said whole)
    same(spokenPieces(["نسخه‌ی 2.05 از a.b@c.com آمد. تمام."]).join("|"), "نسخه‌ی 2.05 از a.b@c.com آمد. تمام.", "pieces to be said");
    same(spokenPieces(["یک دو سه.", "چهار پنج."], 10).join("|"), "یک دو سه.|چهار پنج.", "pieces cut at the ends of sentences");
    await shut("aboutPanel");
  });
  test("the shelf opens, lists the books, and shuts", async () => {
    await home();
    await tap("shelfSpot");
    await until(() => !el("shelfView").hidden, "the shelf");
    // (a screen reader stays in it: found with TalkBack, which went on to the page behind)
    const behind = () => [...document.body.children].filter(e => shown(e) && !e.inert && e.id !== "srLive" && !/^(status|alert)$/.test(e.getAttribute("role")));
    same(behind().map(nameOf).join(), nameOf(el("shelfView")), "what can be reached while the shelf is open");
    // (the photos beside Samad's portrait: each is drawn, and opens large over the shelf)
    if (el("shelfView").classList.contains("as-list")) await tap("shelfAsList");
    const photos = [...el("shelfPhotos").querySelectorAll("button")];
    same(photos.length, 8, "photos on the shelf");
    for (const p of photos) {
      p.scrollIntoView({ block: "nearest", inline: "center" });
      await until(() => p.querySelector("img").naturalWidth > 0, nameOf(p) + " is drawn");
      await tap(p); await until(() => !el("photoPanel").hidden && el("photoLarge").naturalWidth > 0, "the photo, large");
      fits(el("photoLarge"), "the large photo"); check(/[آ-ی]/.test(el("photoLarge").alt), "the photo says nothing to who cannot see it");
      check(khanaBack(), "Back"); await until(() => el("photoPanel").hidden, "Back shuts the photo");
      check(!el("shelfView").hidden, "Back shut the shelf with the photo");
    }
    if (!el("shelfAsList").hidden && shown(el("shelfAsList"))) await tap("shelfAsList");
    check(el("shelfBooks").querySelectorAll("button").length >= 30, "few books: " + el("shelfBooks").querySelectorAll("button").length);
    await tap("shelfClose");
    await until(() => el("shelfView").hidden, "the shelf shuts");
    check(!el("welcome").closest("[inert]") && document.activeElement !== document.body, "the first page cannot be used after the shelf");
    // a question over the page: the same, and afterwards the page is back
    askConfirm("آزمایش").then(() => {}); await wait(30);
    same(behind().length, 1, "what can be reached under a question");
    await tap(document.querySelector(".confirm-no")); check(!el("welcome").closest("[inert]"), "the first page cannot be used after a question");
  });
  test("a reader who comes back sees the last book and its page first", async () => {
    const box = el("keepRecentBox"), keep = on => { box.checked = on; box.dispatchEvent(new Event("change")); };
    await home();
    check(/[آ-ی]/.test(el("shelfOpen2").innerText), "the books button has no name to see");
    if (document.documentElement.classList.contains("android-reader")) check(!shown(el("speakUiHint")), "a phone is told of keys it has not");
    keep(false); check(!shown(el("continueCard")), "a book is named though «کتاب‌های اخیر» is off");
    try {
      keep(true); await until(() => el("toast").textContent.includes("قفل برنامه"), "it is said who can see the names"); await book(); const older = S.doc.name; await until(() => recentList().some(r => r.name === older), "the first book is kept");
      await book(); const last = S.doc.name; goToPage(2); await until(() => S.page === 2 && S.paras.length, "page 2");
      await until(() => recentHave && recentList()[0].name === last && recentHave.has(recentList()[0].key), "the second book is kept");
      const pages = S.doc.pages; await home(); await until(() => shown(el("continueCard")), "the card");
      check(el("welcome").firstElementChild === el("continueCard"), "the card is not the first thing on the page");
      check(last.startsWith(el("continueName").textContent.replace(/[\u2066\u2069]/g, "")), `the name: ${el("continueName").textContent}, not ${last}; ` + JSON.stringify(recentList()));
      check(latinDigits(el("continueWhere").textContent).includes(`2 از ${pages}`), "the page: " + el("continueWhere").textContent);
      await until(() => el("recentList").querySelectorAll(".recent-open").length === recentList().length - 1, "the older books below");
      whole(el("welcome")); noSideScroll("the first page with the card");
      await tap("continueOpen"); await until(() => S.doc && S.doc.name === last && S.page === 2 && S.paras.length, "the same book on page 2");
      await home(); await until(() => shown(el("continueCard")), "the card again");
      await tap(el("continueCard").querySelector(".recent-del")); await until(() => el("continueName").textContent && !last.startsWith(el("continueName").textContent), "the older book takes its place");
    } finally { keep(false); }
    check(!shown(el("continueCard")) && !shown(el("recentBooks")), "books are named after the setting is turned off");
  });
  test("the blackboard opens, grows, shrinks and goes back", async () => {
    await home();
    await tap("boardBio");
    await until(() => !el("bioPanel").hidden, "the large board");
    check(el("bioPanel").querySelector(".bio-card").textContent.includes("اسم من اولدوز است"), "the words of «اولدوز» are not there");
    const a = el("bioPct").textContent;
    await tap("bioIn"); await tap("bioIn");
    check(el("bioPct").textContent !== a, "«larger» does nothing");
    await tap("bioOut");
    check(khanaBack(), "Back"); await until(() => el("bioPanel").hidden, "Back shuts it");
  });

  /* ---------------- settings ---------------- */
  test("every group of the settings shows its settings", async () => {
    await home(); await menu("moreTools"); await tap("settingsBtn");
    const seen = new Set();
    for (const b of el("setTabs").querySelectorAll("button")) {
      await tap(b);
      const f = [...document.querySelectorAll("#settings .panel-body > .field")].filter(shown);
      check(f.length, "an empty group: " + b.textContent);
      f.forEach(x => seen.add(x)); whole(el("settings"));
      fits(el("settings").firstElementChild, "settings");
    }
    const lost = [...document.querySelectorAll("#settings .panel-body > .field")].filter(f => !f.hidden && !seen.has(f)).map(f => f.id || f.textContent.trim().slice(0, 30));
    same(lost.join(), "", "settings in no group");
    type("setFind", "پس‌زمینه"); check(shown(el("themePick")), "the search does not find the background colour");
    // (words that are not on the screen find it too; what this device does not have stays away)
    type("setFind", "دیسلکسی"); check(shown(document.querySelector("#settings input[name=font]")), "«دیسلکسی» does not find the fonts");
    const absent = [...document.querySelectorAll("#settings .field[hidden]")];
    type("setFind", ""); check(absent.every(f => f.hidden), "the search brought out a setting this device does not have"); await shut("settings");
  });
  test("theme, font and size change what is seen, and come back", async () => {
    await book(3);
    const p = () => getComputedStyle(el("textView").querySelector("p"));
    const old = { theme: S.settings.theme, font: S.settings.font, fontSize: S.settings.fontSize, lineHeight: S.settings.lineHeight };
    const looks = new Set();
    for (const r of document.querySelectorAll("input[name=theme]")) { r.checked = true; r.onchange(); await wait(20); looks.add(getComputedStyle(document.body).backgroundColor + p().color); }
    check(looks.size >= 3, "the backgrounds look alike: " + looks.size);
    const fonts = new Set();
    for (const r of document.querySelectorAll("input[name=font]")) { r.checked = true; r.onchange(); await wait(20); fonts.add(p().fontFamily); }
    check(fonts.size >= 2, "the fonts look alike");
    setSetting("fontSize", 18); await wait(20); const s = parseFloat(p().fontSize);
    setSetting("fontSize", 40); await wait(20); check(parseFloat(p().fontSize) > s * 1.5, "the size does not change");
    noSideScroll("very large text");
    for (const k in old) setSetting(k, old[k]);
  });
  test("large text for poor sight goes on and off", async () => {
    await book(3);
    if (!shown(el("lowVisionTop"))) return "not on this screen";
    const f = () => parseFloat(getComputedStyle(el("textView").querySelector("p")).fontSize), a = f();
    await tap("lowVisionTop"); check(f() > a, "the text does not grow"); whole(document.body); noSideScroll("large text");
    await tap("lowVisionTop"); same(f(), a, "the size afterwards");
  });

  /* ---------------- an open book ---------------- */
  test("a book opened the moment another is closed stays open", async () => {
    await home(); await setSetting("autoPlay", false);
    for (let n = 1; n <= 25; n++) {
      await openFile(new File(["سلام. این کتاب شماره‌ی " + n + " است."], `پشت سر هم ${Date.now()}.txt`, { type: "text/plain" }));
      check(S.doc && S.paras.length, `the ${n}th opened as an empty page`); closeCurrentDoc(true);
    }
  });
  test("a file that cannot be opened says so where it is seen", async () => {
    await home();
    await openFile(new File([new Uint8Array([1, 2, 3, 4])], "خراب.pdf", { type: "application/pdf" }));
    check(!S.doc && !S.opening, "it was opened");
    const said = [el("note"), el("toast")].filter(e => shown(e) && e.textContent.trim());
    check(said.length, "nothing is said"); check(said.some(e => !reach(e)), "it is said where nobody sees it: " + said.map(e => nameOf(e) + ": " + reach(e)).join("; "));
  });
  // (translated or read from a picture, a first page can take a minute; the app said «wait until the file opens» for as long)
  test("another book can be opened while the first page of one is still being prepared, and a page turned to meanwhile is not left again", async () => {
    const real = window.fetch, held = []; let slow = "";
    window.fetch = (u, x) => { const s = String(u && u.url || u); if (/\/api\/tts(\?|$)/.test(s)) return Promise.resolve(quiet(1)); return slow && /\/api\/page\?/.test(s) && s.includes(slow) ? new Promise((ok, no) => held.push(() => real(u, x).then(ok, no))) : real(u, x); };
    const let_go = () => { slow = ""; held.splice(0).forEach(f => f()); }, file = name => new File([Array.from({ length: 40 }, (_, i) => `بند ${i + 1}. ` + PARA).join("\n\n") + Date.now()], name, { type: "text/plain" });
    try {
      await home(); await setSetting("autoPlay", false); slow = "&n=1&"; const first = openFile(file("کند.txt")); await until(() => S.doc && S.doc.name === "کند.txt" && !S.opening, "the book is there", 5000); check(!S.paras.length, "its page is there already: nothing is tested");
      slow = "nothing"; await openFile(file("تند.txt")); same(S.doc.name, "تند.txt", "the book opened after it"); check(S.paras.length > 3, "no text"); let_go(); await first; await wait(200);
      check(S.doc.name === "تند.txt" && S.paras.length > 3 && !S.opening && !reader.active, "the slow book came back over the other");
      if (options.reading === false || phone) return;
      await home(); await setSetting("autoPlay", true); slow = "&n=1&"; const book = openFile(file("سوم.txt")); await until(() => S.doc && S.doc.name === "سوم.txt" && !S.opening, "the third book", 5000);
      loadPage(3); let_go(); await book; await until(() => reader.active, "the reading", 8000); same(`${S.page}/${reader.queue.length ? reader.queue[0].page : 3}`, "3/3", "read from the page turned to"); stopReading();
    } finally { let_go(); window.fetch = real; await setSetting("autoPlay", false); }
  });
  test("a damaged book of any kind leaves the open one as it was: its other pages are still there", async () => {
    await book(3); const first = S.doc, zip = [80, 75, 3, 4, ...new Array(300).fill(9)];
    for (const [name, bytes] of [["خراب.epub", zip], ["خراب.odt", zip], ["خراب.docx", zip], ["خراب.rtf", [1, 2, 3]], ["خالی.txt", []], ["بی‌متن.html", [...new TextEncoder().encode("<html></html>")]]]) {
      el("toast").hidden = true; await openFile(new File([new Uint8Array(bytes)], name)); check(S.doc === first && !S.opening && shown(el("toast")), name + ": it is not said that it does not open");
      pageCache.clear(); await loadPage(S.page === 2 ? 3 : 2); check(S.paras.join(" ").includes(PARA), `after ${name}, on another page of the open book: ` + el("textView").textContent.slice(0, 90));
    }
  });
  test("a screen reader hears a paragraph's own words first: no hint before each on a phone", async () => {
    await book();
    const p = el("textView").querySelector("p[data-i]"), android = document.documentElement.classList.contains("android-reader");
    check(p.textContent.trim().length > 3, "the paragraph is empty"); check(!p.hasAttribute("aria-label"), "a label hides the words");
    check(android ? !p.hasAttribute("title") && !p.hasAttribute("aria-description") : p.hasAttribute("title"), android ? "TalkBack says a hint before the words" : "the hint is gone");
    check(/بزنید/.test(el("readingTip").textContent), "nothing says how to read from a sentence");
  });
  test("the page tools turn the pages", async () => {
    await book();
    const last = S.doc.pages, on = n => until(() => S.page === n && S.paras.length && latinDigits(el("pageInput").value) === String(n), "page " + n);
    const go = async (id, n) => { if (!shown(el(id))) await tap("quickPage"); await tap(id); await on(n); };
    check(el("prev").disabled && el("first").disabled, "«back» is not off on page 1");
    await go("next", 2); await go("next", 3); await go("prev", 2); await go("last", last);
    check(el("next").disabled && el("last").disabled, "«next» is not off on the last page");
    await go("first", 1);
    el("pageInput").value = "۳"; el("pageInput").dispatchEvent(new FocusEvent("blur")); await on(3);
    key("ArrowLeft"); await on(4); key("ArrowRight"); await on(3);
    whole(el("docTools")); noSideScroll("open book"); fits(el("docTools"), "the player");
  });
  test("the reading bar is one slim row, and its panel opens and shuts", async () => {
    await book();
    const bar = [...el("dockMain").children], row = () => bar.filter(shown), cut = () => row().filter(b => b.scrollWidth > b.clientWidth + 1).map(nameOf).join(", ");
    same(row().map(b => b.id).join(), "quickPage,barPrev,play,barNext,dockMore", "the buttons");
    row().forEach(b => { const r = b.getBoundingClientRect(); check(r.width >= 44 && r.height >= 44, nameOf(b) + " is small"); check((b.getAttribute("aria-label") || "").length > 3, b.id + " has no name for a screen reader"); });
    check(el("docTools").getBoundingClientRect().height < 80 * Math.max(1, S.settings.uiScale || 1) * letters() || phone, "the bar is tall"); same(cut(), "", "cut words");
    await tap("barNext"); await until(() => S.page === 2, "page 2"); await tap("barPrev"); await until(() => S.page === 1, "page 1");
    for (const [id, close] of [["quickPage", () => khanaBack()], ["dockMore", () => { key("Escape"); return true; }]]) {
      await tap(id); await until(() => shown(el("dockPanel")), "the panel"); same(el(id).getAttribute("aria-expanded"), "true", id);
      check(el("dockPanel").contains(document.activeElement), "the panel does not get the focus"); whole(el("docTools")); fits(el("docTools"), "the bar with its panel"); noSideScroll("the panel");
      check(close() && !shown(el("dockPanel")), id + ": it does not shut"); same(document.activeElement && document.activeElement.id, id, "the focus afterwards"); same(el(id).getAttribute("aria-expanded"), "false", id);
    }
    await tap("dockMore"); el("mainContent").dispatchEvent(new PointerEvent("pointerdown", { bubbles: true })); check(!shown(el("dockPanel")), "a touch on the book does not shut it");
    // (the largest letters there are, the phone's own twice and the app's 1.5: no word cut, and nothing past the edges)
    const old = document.documentElement.style.getPropertyValue("--ui-scale");
    try { document.documentElement.style.setProperty("--ui-scale", letters() > 1.2 ? "1.5" : phone ? "2" : "3"); await wait(80); fitDock(); await wait(80); same(cut(), "", "cut words, very large"); fits(el("docTools"), "very large"); noSideScroll("very large letters"); }
    finally { document.documentElement.style.setProperty("--ui-scale", old); await wait(80); fitDock(); }
  });
  test("the top of a book: its name, and buttons with their words", async () => {
    await book(3);
    const tops = [el("bookTools").querySelector("summary"), el("closeDocBtn"), el("moreTools").querySelector("summary")];
    tops.forEach(b => { check(!reach(b), reach(b)); check(shown(b.querySelector(".top-mini-label")), nameOf(b) + " has no word"); });
    const y = tops.map(b => Math.round(b.querySelector(".top-mini-label").getBoundingClientRect().top)); check(Math.max(...y) - Math.min(...y) <= 1, "the words are not in one line: " + y);
    check(shown(el("fileName")) && !/\.txt/.test(el("fileName").textContent), "the name: " + el("fileName").textContent);
    await menu("moreTools"); el("toast").hidden = true; check(!reach(el("openFileBtn")), "another book: " + reach(el("openFileBtn")));
    khanaBack();
  });
  // a menu or a panel that is open: as wide as its buttons need, all of it on the screen, no button cut off or lying on another
  async function wholeMenu(box, what) {
    let bad = [];
    for (let k = 0; k < 20; k++) { bad = notWhole(box, what); if (!bad.length) return; await wait(60); } // (the bar above it may just have grown)
    check(false, what + ": " + bad.slice(0, 5).join("; "));
  }
  function notWhole(box, what) {
    const r = box.getBoundingClientRect(), bad = [];
    if (r.left < -1 || r.right > innerWidth + 1 || r.top < -1 || r.bottom > innerHeight + 1) bad.push(`it goes off the screen: ${[r.left, r.top, r.right, r.bottom].map(Math.round)} of ${innerWidth}×${innerHeight}`);
    if (box.scrollWidth > box.clientWidth + 2) bad.push(`it is ${box.scrollWidth} wide in ${box.clientWidth}`);
    const all = [...box.querySelectorAll("button, input, select, summary")].filter(b => shown(b) && b.type !== "hidden");
    check(all.length, what + ": nothing in it");
    all.forEach((b, i) => {
      const q = b.getBoundingClientRect();
      if (q.left < r.left - 1 || q.right > r.right + 1) bad.push(nameOf(b) + " is cut at the side");
      if (b.tagName === "BUTTON" && b.scrollWidth > b.clientWidth + 3) bad.push(nameOf(b) + " is too narrow for its words");
      for (const c of all.slice(i + 1)) { const p = c.getBoundingClientRect(); if (!b.contains(c) && Math.min(q.right, p.right) - Math.max(q.left, p.left) > 3 && Math.min(q.bottom, p.bottom) - Math.max(q.top, p.top) > 3) bad.push(nameOf(b) + " lies on " + nameOf(c)); }
    });
    return bad;
  }
  const letterSizes = [["usual letters", async () => {}], ["large letters", on => setSetting("uiScale", on ? 1.5 : 1)], ["poor sight", async on => { if (on !== !!S.settings.lowVision) toggleLowVision(); }]];
  test("each menu opens whole on the screen: without a book and with one, in letters of every size", async () => {
    for (const withBook of [false, true]) {
      if (withBook) await book(3); else await home();
      for (const [size, turn] of letterSizes) {
        await turn(true); applySettings(); await wait(80); const where = `${size}, ${withBook ? "a book open" : "no book"}`;
        try {
          for (const id of ["moreTools", "bookTools"]) {
            if (!shown(el(id).querySelector("summary"))) continue;
            await menu(id); await wait(60); await wholeMenu(el(id).querySelector(".more-menu, .book-menu"), `${id} (${where})`); khanaBack(); await until(() => !el(id).open, id + " shuts");
          }
          const answer = askConfirm("همه‌ی ویرایش‌ها، صدای شما، تنظیمات، اصلاح‌های تلفظ و کتاب‌های اخیر از این دستگاه پاک شود؟ اگر قفل برنامه روشن باشد، خاموش هم می‌شود. این کار برگشت ندارد.");
          await wait(60); await wholeMenu(document.querySelector(".confirm-box"), `a question (${where})`); await tap(document.querySelector(".confirm-no")); same(await answer, false, "the answer «انصراف»");
          if (withBook) {
            await tap("dockMore"); await until(() => shown(el("dockPanel")), "the panel"); await wait(60); await wholeMenu(el("dockPanel"), `the reading bar's panel (${where})`);
            await tap("sleepBtn"); await until(() => shown(el("sleepMenu")), "the sleep menu"); await wait(60); await wholeMenu(el("sleepMenu"), `the sleep timer's menu (${where})`); khanaBack(); await until(() => !shown(el("sleepMenu")), "the sleep menu shuts");
          }
        } finally { for (let k = 0; k < 4 && khanaBack(); k++) await wait(20); await turn(false); applySettings(); }
      }
    }
  });
  test("the buttons over a chosen word lie beside each other, and the keyboard's link stays out of sight, in letters of every size", async () => {
    await book(3); await until(() => document.querySelector("#textView .w") && pageWords.key === wordsKey(), "its words"); const known = pageWords.hard;
    for (const [size, turn] of letterSizes) {
      await turn(true); applySettings(); await wait(80);
      try {
        const link = el("skipContent").getBoundingClientRect(); check(link.height > 20 && link.bottom < -10, `the link hangs into the screen (${size}): ${Math.round(link.top)} to ${Math.round(link.bottom)}`);
        // (a page whose window is not in front, as on the Mac here, has no keyboard to come to it)
        el("skipContent").focus(); if (el("skipContent").matches(":focus")) await until(() => { const r = el("skipContent").getBoundingClientRect(); return r.top >= 0 && r.bottom < innerHeight && r.left >= 0 && r.right <= innerWidth; }, `the link shows itself when the keyboard comes to it (${size})`, 3000); el("skipContent").blur();
        const word = [...document.querySelectorAll("#textView .w")].find(w => stripWordPunct(w.textContent).length > 3), bare = stripWordPunct(word.textContent); pageWords.hard = [...known, { p: -1, s: -1, word: bare, shown: bare }];
        getSelection().removeAllRanges(); await wait(300); const all = document.createRange(); all.selectNodeContents(word); getSelection().addRange(all);
        await until(() => ["meanChip", "markChip", "fixWord"].every(id => shown(el(id))), `the three buttons (${size})`); await wholeMenu(document.querySelector(".word-chips"), `the buttons over a word (${size})`);
      } finally { pageWords.hard = known; getSelection().removeAllRanges(); await turn(false); applySettings(); }
    }
  });
  test("the sentence in large letters at the top follows the word being read, however long the sentence is", async () => {
    await book(3); await setSetting("captionOn", true); applySettings(); const c = el("caption");
    try {
      const words = [...document.querySelectorAll("#textView .w")].slice(0, 120); check(words.length > 60, "too few words: " + words.length);
      showCaption(words); await wait(60); check(shown(c) && c.scrollHeight > c.clientHeight + 20, "the sentence fits its box: nothing to follow");
      const box = c.getBoundingClientRect(), bar = document.querySelector("header.bar").getBoundingClientRect(); check(box.top >= bar.bottom - 2, "it is under the top bar");
      for (const k of [0, 25, 60, words.length - 1, 3]) {
        followCaption(k); const w = c.children[k].getBoundingClientRect(); same(c.children[k].textContent, words[k].textContent, "word " + k);
        check(w.top >= box.top - 1 && w.bottom <= box.bottom + 1, `word ${k} is out of sight: ${Math.round(w.top)}–${Math.round(w.bottom)} in ${Math.round(box.top)}–${Math.round(box.bottom)}`);
      }
    } finally { c.hidden = true; await setSetting("captionOn", false); applySettings(); }
  });
  test("the last line of a page is not under the player", async () => {
    await book(3);
    // (two seconds for the page to take its height and the player its own)
    let p, d;
    for (let k = 0; k < 14; k++) {
      scrollTo(0, document.documentElement.scrollHeight); await wait(150);
      p = [...el("textView").querySelectorAll("p[data-i]")].pop().getBoundingClientRect(); d = el("docTools").getBoundingClientRect();
      if (p.bottom <= d.top + 2 || d.top < 5) break;
    }
    check(p.bottom <= d.top + 2 || d.top < 5, `the text ends at ${Math.round(p.bottom)}, the player starts at ${Math.round(d.top)}`);
    scrollTo(0, 0);
  });
  test("speed and text size by their buttons", async () => {
    await book(3);
    await dock("faster");
    const v = () => Number(S.settings.speed); resetSpeed();
    await tap("faster"); check(v() > 1, "faster: " + v()); await tap("slower"); await tap("slower"); check(v() < 1, "slower: " + v()); await tap("speedChip"); same(v(), 1, "speed again");
    await menu("bookTools");
    const a = S.settings.fontSize; await tap("fontUp"); check(S.settings.fontSize > a, "larger"); await tap("fontDown"); same(S.settings.fontSize, a, "smaller again");
    khanaBack();
  });
  test("search on the page, in the book, and the contents", async () => {
    await book();
    await menu("bookTools"); type("q", "باران");
    await until(() => el("textView").querySelectorAll("mark").length > 0, "marks on the page"); type("q", "");
    await tap("bookSearchBtn"); await until(() => !el("bookSearchPanel").hidden, "the search window");
    type("bsQ", "نشانی"); await tap("bsGo"); await until(() => el("bsList").querySelectorAll("button").length === 1, "one place found"); whole(el("bookSearchPanel"));
    await shut("bookSearchPanel");
    await menu("bookTools"); await tap("tocBtn"); await until(() => !el("tocPanel").hidden, "the contents");
    await until(() => !el("tocStatus").textContent.includes("در جست‌وجوی"), "the chapters");
    type("tocPage", "۲"); await tap("tocGo"); await until(() => S.page === 2 && el("tocPanel").hidden, "page 2");
  });
  test("every tool of the open book's menu can be pressed", async () => {
    await book(3); await menu("bookTools");
    el("toast").hidden = true;
    const box = el("bookTools").querySelector(".book-menu"); fits(box, "the menu"); whole(box);
    for (const b of box.querySelectorAll("button")) if (shown(b) && !b.disabled) {
      b.scrollIntoView({ block: "center" }); await wait(30);
      const why = reach(b); check(!why, nameOf(b) + ": " + why);
    }
    check(khanaBack() && !el("bookTools").open, "Back shuts the menu");
  });
  test("a paragraph is changed, and the change is taken back", async () => {
    await book(3); await menu("bookTools"); await tap("editBtn");
    await until(() => S.editing && !el("editBar").hidden, "editing"); whole(el("editBar"));
    const p = el("textView").querySelector("p[data-i]"), was = p.textContent;
    p.focus(); p.textContent = "متن تازه‌ی این بند."; p.dispatchEvent(new FocusEvent("focusout", { bubbles: true }));
    await until(() => S.paras[0] === "متن تازه‌ی این بند.", "the new text");
    await tap("edWordBtn"); await until(() => !el("wordPanel").hidden, "the word window"); whole(el("wordPanel")); await shut("wordPanel");
    await tap("edUndo"); await until(() => S.paras[0] === was, "the old text");
    await tap("edDone"); await until(() => !S.editing && el("editBar").hidden, "editing ends");
  });
  test("bookmarks: one is made, listed and gone to", async () => {
    await book(); goToPage(2); await until(() => S.page === 2 && S.paras.length, "page 2");
    await menu("bookTools");
    if (el("bookmarkBtn").hidden) return "no bookmarks for this book";
    await tap("bookmarkBtn"); await until(() => !el("bookmarkPanel").hidden, "the bookmarks");
    // (a new book: until its own list is there, the panel shows the one of the book before)
    await until(() => !el("marksList").querySelector("li"), "a new book without bookmarks"); await wait(300);
    const n = el("marksList").querySelectorAll("li").length;
    await tap("markHere"); await until(() => el("marksList").querySelectorAll("li").length === n + 1, "one more bookmark (" + n + " before; the page says: " + (el("toast").textContent || "nothing").slice(0, 60) + ")"); whole(el("bookmarkPanel"));
    if (!el("bookmarkPanel").hidden) await shut("bookmarkPanel");
  });
  test("the sleep timer's menu", async () => {
    await book(3);
    await dock("sleepBtn");
    await tap("sleepBtn"); await until(() => !el("sleepMenu").hidden, "the menu"); fits(el("sleepMenu"), "sleep menu"); whole(el("sleepMenu"));
    el("toast").hidden = true;
    const b = [...el("sleepMenu").querySelectorAll("button")].find(shown); check(!reach(b), "its first button: " + reach(b));
    check(el("sleepMenu").getBoundingClientRect().top >= 0, "the menu leaves the screen at the top");
    check(khanaBack() && el("sleepMenu").hidden, "Back shuts it");
  });
  test("the save windows, for sound and for EPUB", async () => {
    await book(3);
    for (const id of ["mp3Btn", "epubBtn"]) {
      await menu("bookTools"); await tap(id); await until(() => !el("mp3").hidden, id); fits(el("mp3").firstElementChild, id); whole(el("mp3"));
      const b = el("mp3Start"); b.scrollIntoView({ block: "center" }); await wait(50); check(!reach(b), "the start button: " + reach(b)); await shut("mp3");
    }
  });
  test("a typed text opens to be read", async () => {
    await home(); await tap("typeBtn2"); type("typeText", "سلام. امروز هوا خوب است."); whole(el("typePanel"));
    el("typeRead").scrollIntoView({ block: "center" }); await wait(50);
    check(!reach(el("typeRead")), "the read button: " + reach(el("typeRead")));
    await openTyped(); await until(() => S.doc && S.doc.isTyped && /هوا خوب/.test(S.paras.join()), "the text"); check(el("typePanel").hidden, "the window stays");
  });
  test("the words of the page: a meaning, a doubtful word, and the marks under them", async () => {
    await home(); await tap("typeBtn2"); type("typeText", "پیرزن چارقدش را سر کرد. قشون‌ها از کنار قنات گذشتند."); await openTyped();
    await until(() => S.doc && S.doc.isTyped && /چارقد/.test(S.paras.join()), "the text");
    await until(() => document.querySelectorAll("#textView .w.hard").length === 3, "three marked words");
    same([...document.querySelectorAll("#textView .w.hard")].map(w => w.textContent.replace(/[.]/g, "")).join(), "چارقدش,قشون‌ها,قنات", "the marked words");
    await menu("bookTools"); await tap("wordsBtn"); await until(() => !el("wordsPanel").hidden, "the words");
    same(el("hardList").children.length, 3, "meanings"); check(/روسری/.test(el("hardList").children[0].textContent), "«چارقد»: " + el("hardList").children[0].textContent);
    check(el("doubtBox").hidden && el("hardNone").hidden, "what is not there shows");
    // (as on a scanned page, with a word that no list has)
    pageWords.doubt = [{ p: 0, s: 0, word: "پیرزن" }]; showPageWords(); check(shown(el("doubtBox")), "the doubtful words"); whole(el("wordsPanel")); noSideScroll("the words");
    await tap("wordMarks"); same(document.querySelectorAll("#textView .w.hard").length, 0, "marks turned off"); await tap("wordMarks"); same(document.querySelectorAll("#textView .w.hard").length, 3, "marks turned on again");
    await tap(el("doubtList").querySelector("button")); await until(() => !el("wordPanel").hidden, "the word's window"); same(el("edFrom").value, "پیرزن", "its word"); await shut("wordPanel");
  });
  if (options.reading !== false) test("a word heard wrong is kept, listed, and taken away; the reading waits and goes on", async () => {
    await book(3); await jpost("/api/misread", { words: [] });
    await tap("play"); await until(() => reader.active && !reader.paused && pieceNow(), "it reads", 60000);
    await dock("misreadBtn"); await tap("misreadBtn"); await until(() => !el("misPanel").hidden, "the window");
    check(reader.paused, "the reading does not wait"); check(el("misSave").disabled, "it can be kept with no word chosen"); whole(el("misPanel")); fits(el("misPanel").firstElementChild, "the window");
    const b = el("misWords").querySelector("button"), word = b.textContent; await tap(b); same(b.getAttribute("aria-pressed"), "true", "the word chosen");
    await tap("misSave"); await until(() => el("misPanel").hidden, "it shuts"); await until(() => reader.active && !reader.paused, "the reading does not go on", 8000);
    await dock("stop"); await tap("stop"); await until(() => !reader.active, "stopped");
    await menu("bookTools"); await tap("wordsBtn"); await until(() => !el("wordsPanel").hidden && el("misList").children.length === 1, "one word in the list");
    same(el("misList").querySelector("b").textContent, word, "the word"); check(shown(el("misCopy")), "no way to copy it"); whole(el("wordsPanel"));
    await tap([...el("misList").querySelectorAll("button")].pop()); await until(() => !el("misList").children.length && shown(el("misNone")), "it is taken away");
    await until(async () => !(await jget("/api/misread")).words.length, "it is taken from the disk"); await shut("wordsPanel");
  });
  test("the voices window", async () => {
    await book(3);
    await dock("dockVoiceBtn"); await tap("dockVoiceBtn"); await until(() => !el("voicePanel").hidden, "the voices"); check(el("voicePanelCards").children.length >= 2, "few voices"); whole(el("voicePanel")); await shut("voicePanel");
  });

  /* ---------------- a PDF ---------------- */
  test("a voice's sample stopped just as it begins: nothing is said of it", async () => {
    await home();
    const a = el("audio"), whole = HTMLMediaElement.prototype.play;
    el("toast").hidden = true;
    a.play = function () { const p = whole.call(this); this.pause(); return p; }; // (as when another button is pressed at that moment)
    try { await previewVoice(S.settings.voice); } finally { delete a.play; }
    check(el("toast").hidden, "it says: " + el("toast").textContent);
  });
  test("a PDF: its text, its picture, zoom and turning", async () => {
    await home(); await setSetting("autoPlay", false);
    const file = await (await api("/books/samad-05.pdf")).blob();
    await openFile(new File([file], "کتاب.pdf", { type: "application/pdf" }));
    await until(() => S.doc && S.doc.engine === "pdfjs" && S.doc.pages > 1, "the PDF", 40000);
    goToPage(2); await until(() => S.page === 2 && S.paras.join("").length > 40, "the text of page 2", 30000);
    await menu("bookTools"); await tap("viewPage");
    await until(() => shown(el("pageImg")) && el("pageImg").naturalWidth > 200, "the picture of the page", 30000); noSideScroll("page picture");
    const t = () => el("pageStage").style.transform;
    for (const [id, test_] of [["zoomIn", v => /scale\(1\.1/.test(v)], ["zoomReset", v => v === ""], ["zoomOut", v => /scale\(0\.9/.test(v)], ["zoomReset", v => v === ""], ["rotRight", v => /rotate\(90deg/.test(v)], ["rotLeft", v => v === ""]]) {
      if (!shown(el("zoomBtn"))) await menu("bookTools");
      await tap("zoomBtn"); await until(() => !el("zoomMenu").hidden, "the zoom menu"); fits(el("zoomMenu"), "zoom menu"); await tap(id); check(test_(t()), id + " gives " + (t() || "nothing"));
    }
    if (el("bookTools").open) khanaBack();
    const src = el("pageImg").src; await tap("barNext"); await until(() => S.page === 3 && el("pageImg").src !== src && el("pageImg").naturalWidth > 200, "the next picture", 30000);
    await menu("bookTools"); await tap("viewText"); await until(() => shown(el("textView")), "the text again");
  });

  // a PDF of these objects; the first is its catalogue
  function pdfOf(objs) {
    let pdf = "%PDF-1.4\n"; const at = objs.map((x, i) => { const k = pdf.length; pdf += `${i + 1} 0 obj${x}endobj\n`; return k; }), end = pdf.length;
    return pdf + `xref\n0 ${objs.length + 1}\n0000000000 65535 f \n` + at.map(k => String(k).padStart(10, "0") + " 00000 n \n").join("") + `trailer<</Size ${objs.length + 1}/Root 1 0 R>>\nstartxref\n${end}\n%%EOF`;
  }
  const hexOf = bytes => Array.from(bytes, b => b.toString(16).padStart(2, "0")).join("") + ">", INK = "q 595 0 0 842 0 0 cm /P Do Q";
  // a scanned book: each page is a picture of its lines, and nothing else
  async function scan(name, pages) {
    await document.fonts.load("46px Vazirmatn", PARA);
    const objs = ["<</Type/Catalog/Pages 2 0 R>>", `<</Type/Pages/Kids[${pages.map((_, i) => 3 + 3 * i + " 0 R").join(" ")}]/Count ${pages.length}>>`];
    for (const [i, lines] of pages.entries()) {
      const c = document.createElement("canvas"), g = c.getContext("2d"); c.width = 1240; c.height = 1754; g.fillStyle = "#fff"; g.fillRect(0, 0, 1240, 1754);
      g.fillStyle = "#000"; g.font = "46px Vazirmatn, sans-serif"; g.direction = "rtl"; g.textAlign = "right"; lines.forEach((line, k) => g.fillText(line, 1120, 200 + 88 * k));
      const jpeg = hexOf(new Uint8Array(await (await new Promise(ok => c.toBlob(ok, "image/jpeg", 0.9))).arrayBuffer()));
      objs.push(`<</Type/Page/Parent 2 0 R/MediaBox[0 0 595 842]/Resources<</XObject<</P ${5 + 3 * i} 0 R>>>>/Contents ${4 + 3 * i} 0 R>>`, `<</Length ${INK.length}>>stream\n${INK}\nendstream`,
        `<</Type/XObject/Subtype/Image/Width 1240/Height 1754/ColorSpace/DeviceRGB/BitsPerComponent 8/Filter[/ASCIIHexDecode/DCTDecode]/Length ${jpeg.length}>>stream\n${jpeg}\nendstream`);
    }
    return new File([pdfOf(objs)], name, { type: "application/pdf" });
  }
  // five small pages (hurt: the one that is damaged); a chapter begins on the second and on the fourth
  function smallPdf(name, words, hurt = 0) {
    const objs = ["<</Type/Catalog/Pages 2 0 R/Outlines 14 0 R>>", `<</Type/Pages/Kids[${[4, 6, 8, 10, 12].map(k => k + " 0 R").join(" ")}]/Count 5>>`, "<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>"];
    for (let i = 0; i < 5; i++) { const s = `BT /F1 14 Tf 60 700 Td (${words} ${i + 1} of a small book.) Tj ET`; objs.push(hurt === i + 1 ? "<</Type/Nothing/Foo[1 2" : `<</Type/Page/Parent 2 0 R/MediaBox[0 0 595 842]/Resources<</Font<</F1 3 0 R>>>>/Contents ${5 + 2 * i} 0 R>>`, `<</Length ${s.length}>>stream\n${s}\nendstream`); }
    objs.push("<</Type/Outlines/First 15 0 R/Last 16 0 R/Count 2>>", "<</Title(The well)/Parent 14 0 R/Next 16 0 R/Dest[6 0 R/Fit]>>", "<</Title(The rain)/Parent 14 0 R/Prev 15 0 R/Dest[10 0 R/Fit]>>");
    return new File([pdfOf(objs)], name, { type: "application/pdf" });
  }
  // (a scan from an archive was decoded once a page only to learn that it is a picture: minutes before the book opened)
  test("a scanned page tells that it is a picture without the picture being decoded", async () => {
    await home(); const side = 6000, zip = new Response(new Blob([new Uint8Array(side * side).fill(200)]).stream().pipeThrough(new CompressionStream("deflate")));
    const hex = hexOf(new Uint8Array(await zip.arrayBuffer()));
    const objs = ["<</Type/Catalog/Pages 2 0 R>>", "<</Type/Pages/Kids[3 0 R]/Count 1>>", "<</Type/Page/Parent 2 0 R/MediaBox[0 0 595 842]/Resources<</XObject<</P 5 0 R>>>>/Contents 4 0 R>>", `<</Length ${INK.length}>>stream\n${INK}\nendstream`,
      `<</Type/XObject/Subtype/Image/Width ${side}/Height ${side}/ColorSpace/DeviceGray/BitsPerComponent 8/Filter[/ASCIIHexDecode/FlateDecode]/Length ${hex.length}>>stream\n${hex}\nendstream`];
    const pdf = 900001, data = new TextEncoder().encode(pdfOf(objs)).buffer; await pdfCall({ op: "open", pdf, keep: S.doc && S.doc.pdf, data }, [data]);
    try {
      const took = async work => { const t = performance.now(); await work(); return performance.now() - t; };
      // (the first answer may come while the picture is still being decoded: the next ones then wait for it)
      let page; const times = []; for (let i = 0; i < 3; i++) times.push(await took(async () => { page = await pdfCall({ op: "text", pdf, n: 1 }); }));
      const asked = Math.min(times[1], times[2]), drawn = await took(() => pdfCall({ op: "render", pdf, n: 1, width: 500 }));
      check(page.images && !page.items.length, "it is not told as a picture"); check(asked < drawn / 8, `asking takes ${Math.round(asked)} ms, drawing ${Math.round(drawn)} ms: the picture is decoded for both`);
    } finally { await pdfCall({ op: "close", pdf }); }
  });

  // (on a phone the voice has the next page read ahead, some seconds: the reader who turned to it had «no text», until the book was opened again)
  test("a scanned page that is being read at that moment: who turns to it gets its text", async () => {
    await home(); await setSetting("autoPlay", false); await setSetting("translate", false);
    const lines = PARA.split(". ").flatMap(s => s.replace(/(.{28}\S*) /g, "$1\n").split("\n")), text = () => S.paras.join(" "), shows = () => el("textView").textContent.slice(0, 90);
    await openFile(await scan(`اسکن ${Date.now()}.pdf`, [1, 2, 3, 4].map(() => [...lines, ...lines, ...lines])));
    // (a Mac makes its text recognizer ready the first time a new build of the program asks for it: that alone took 50 to 140 seconds)
    await until(() => S.doc && S.doc.pages === 4 && text().includes("پیرمرد"), "the text of its first page", 240000);
    const id = S.doc.id; await givePicture(2); const ahead = jget(`/api/page?doc=${id}&n=2&tr=false`); await wait(40);
    await loadPage(2); check(text().includes("پیرمرد"), "page 2 while it is read ahead: " + shows()); check((await ahead).paragraphs.join(" ").includes("پیرمرد"), "the page read ahead has no text");
    // a picture that did not arrive is given once more; and a page that failed can be tried again
    const real = window.fetch; let lost = 0; window.fetch = (u, x) => /\/api\/page\?.*&n=[34]&/.test(u) && lost-- > 0 ? Promise.resolve(new Response('{"needsPicture":true}', { headers: { "Content-Type": "application/json" } })) : real(u, x);
    try {
      lost = 2; await loadPage(3); check(text().includes("پیرمرد"), "page 3, its picture lost once: " + shows());
      lost = 9; await loadPage(4); check(/آماده نشد/.test(shows()), "page 4 without its picture: " + shows()); check(!/[A-Za-z]{3}/.test(shows()), "the reader is told: " + shows());
      lost = 0; await tap(el("textView").querySelector("button")); await until(() => text().includes("پیرمرد"), "page 4, tried again", 60000);
    } finally { window.fetch = real; await setSetting("translate", true); }
  });
  test("a PDF that does not open leaves the open one as it was, and a damaged page does not shut the others out", async () => {
    await home(); await setSetting("autoPlay", false); await setSetting("translate", false);
    const picture = async pdf => new Uint8Array(await (await pdfCall({ op: "render", pdf, n: 1, width: 500 })).arrayBuffer()).join();
    await openFile(smallPdf("first.pdf", "The first book, page")); const first = S.doc, before = await picture(first.pdf);
    await menu("bookTools"); await tap("viewPage"); const seen = () => shown(el("pageImg")) && el("pageImg").naturalWidth > 200; await until(seen, "the picture of its page", 30000);
    await openFile(new File(["%PDF-1.4\nno real file " + "x".repeat(3000)], "broken.pdf")); check(S.doc === first && /آسیب دیده/.test(el("toast").textContent), "after a broken one: " + el("toast").textContent);
    await until(seen, "its picture is not drawn again", 30000); check(await picture(first.pdf) === before, "its page is another one");
    // (a page asked for while another PDF is being read is still its own)
    const real = window.pdfCall; let during = null; window.pdfCall = (m, t) => { if (m.op === "text" && m.pdf !== first.pdf && !during) during = picture(first.pdf); return real(m, t); };
    try { await openFile(smallPdf("hurt.pdf", "Another book, page", 3)); } finally { window.pdfCall = real; }
    check(during && await during === before, "while another PDF is being read, its page is the other's"); check(S.doc !== first && S.doc.pages === 5, "with one damaged page the others do not open: " + el("toast").textContent);
    check(/صفحه‌ی ۳ /.test(el("toast").textContent), "the damaged page is not said: " + el("toast").textContent); check(await picture(S.doc.pdf) !== before, "the new book shows the old one's page");
    await loadPage(4); check(/4 of a small book/.test(S.paras.join(" ")), "the page after the damaged one: " + S.paras.join(" ")); await loadPage(3); same(S.paras.length, 0, "paragraphs on the damaged page");
    let gone = ""; try { await picture(first.pdf); } catch (e) { gone = e.message; } check(/no document/.test(gone), "the old PDF stays in memory");
    if (el("bookTools").open) khanaBack(); await setSetting("translate", true);
  });

  // (in the Mac app pdf.js is a page of its own. Loaded anew after a book is shut, twice in a row, it could go with the next book in its hands)
  if (window.KHANA_PDF_VIEW) test("a PDF that pdf.js took and did not answer, because it was loaded anew, is given to it again", async () => {
    await home(); await setSetting("autoPlay", false); await setSetting("translate", false);
    const real = window.fetch, lost = []; window.fetch = (u, x) => { const op = (/\/api\/pdfview\?op=(\w+)/.exec(u) || [])[1]; if (!op || lost.filter(o => o === op).length > 1) return real(u, x); lost.push(op); return Promise.resolve(new Response("", { headers: { "X-Khana-Pdf": "again" } })); };
    try { await openFile(smallPdf("again.pdf", "Given twice, page")); } finally { window.fetch = real; await setSetting("translate", true); }
    check(S.doc && S.doc.pages === 5 && /Given twice, page 1/.test(S.paras.join(" ")), "it does not open: " + el("toast").textContent); check(lost.filter(o => o === "open").length === 2 && lost.includes("text"), "asked for: " + lost.join());
  });
  test("a PDF with a password: asked for without a time limit, asked again, given up, and opened", async () => {
    await home(); await setSetting("autoPlay", false); await setSetting("translate", false); await openFile(smallPdf("first.pdf", "The first book, page")); const first = S.doc;
    // (one page, locked with «1234»)
    const locked = () => new File([Uint8Array.from(atob("JVBERi0xLjQKMSAwIG9iajw8L1R5cGUvQ2F0YWxvZy9QYWdlcyAyIDAgUj4+ZW5kb2JqCjIgMCBvYmo8PC9UeXBlL1BhZ2VzL0tpZHNbNCAwIFJdL0NvdW50IDE+PmVuZG9iagozIDAgb2JqPDwvVHlwZS9Gb250L1N1YnR5cGUvVHlwZTEvQmFzZUZvbnQvSGVsdmV0aWNhPj5lbmRvYmoKNCAwIG9iajw8L1R5cGUvUGFnZS9QYXJlbnQgMiAwIFIvTWVkaWFCb3hbMCAwIDU5NSA4NDJdL1Jlc291cmNlczw8L0ZvbnQ8PC9GMSAzIDAgUj4+Pj4vQ29udGVudHMgNSAwIFI+PmVuZG9iago1IDAgb2JqPDwvTGVuZ3RoIDQ1Pj5zdHJlYW0K6lCOvSi5RjKdk0OdQFnvJzbGykaCBgB9KwrsV/b0pE/cAj5/UTtOEA+9qA5nCmVuZHN0cmVhbWVuZG9iago2IDAgb2JqPDwvRmlsdGVyL1N0YW5kYXJkL1YgMS9SIDIvUCAtNC9PPGQwYTk1ZjAyMTk2NjJhNzc0NDQyZmIwNzJlM2Q5ZjE5ZTlkMTMwZWMwOWE0ZDAwNjFlNzhmZTkyMGY3YWI2MmY+L1U8Yjg4ZTMyMWZiNGZmNDEzMGQ5Y2M4NzBkNGJjMGZhZDhjMDU2NmQ0MTUwNmI0MzJlNjQ2MzcyMjliOGUxZWE2ZD4+PmVuZG9iagp4cmVmCjAgNwowMDAwMDAwMDAwIDY1NTM1IGYgCjAwMDAwMDAwMDkgMDAwMDAgbiAKMDAwMDAwMDA1MiAwMDAwMCBuIAowMDAwMDAwMTAxIDAwMDAwIG4gCjAwMDAwMDAxNjIgMDAwMDAgbiAKMDAwMDAwMDI3MiAwMDAwMCBuIAowMDAwMDAwMzYyIDAwMDAwIG4gCnRyYWlsZXI8PC9TaXplIDcvUm9vdCAxIDAgUi9FbmNyeXB0IDYgMCBSL0lEWzw2YjY4NjE2ZTYxMmQ3NDY1NzM3NDJkNmM2ZjYzNmIyMT48NmI2ODYxNmU2MTJkNzQ2NTczNzQyZDZjNmY2MzZiMjE+XT4+CnN0YXJ0eHJlZgo1NDUKJSVFT0Y="), c => c.charCodeAt(0))], "locked.pdf", { type: "application/pdf" });
    const start = window.setTimeout, stop = window.clearTimeout, limits = new Set(); // (the limits for pdf.js that are running)
    window.setTimeout = (f, ms, ...x) => { const id = start(f, ms, ...x); if (ms === 120000 || ms === 45000) limits.add(id); return id; }; window.clearTimeout = id => { limits.delete(id); stop(id); };
    const asked = async again => { await until(() => shown(el("pwPanel")), "the password is not asked for", 30000); check(/درست نیست/.test(el("pwHint").textContent) === again, "it says: " + el("pwHint").textContent); fits(el("pwPanel").firstElementChild, "password window"); same(limits.size, 0, "limits running while the password is being written"); };
    try {
      let opening = openFile(locked()); await asked(false); khanaBack(); await opening;
      check(S.doc === first && /رمز/.test(el("toast").textContent), "given up: " + el("toast").textContent); check((await pdfCall({ op: "render", pdf: first.pdf, n: 1, width: 300 })) instanceof Blob, "the first book's pages are gone");
      opening = openFile(locked()); await asked(false); el("pwInput").value = "0000"; await tap("pwOk"); await until(() => !shown(el("pwPanel")) || /درست نیست/.test(el("pwHint").textContent), "the answer"); await asked(true);
      el("pwInput").value = "1234"; await tap("pwOk"); await opening; check(S.doc !== first && /A locked page/.test(S.paras.join(" ")), "with the right one: " + el("toast").textContent + S.paras.join(" "));
      await until(() => limits.size === 0, "a limit goes on running"); same(el("pwInput").value, "", "what stays written in the password window");
    } finally { window.setTimeout = start; window.clearTimeout = stop; }
    await setSetting("translate", true);
  });

  test("a PDF's own table of contents: in the bookmarks, among the chapters, and it leads to its page", async () => {
    await home(); await setSetting("autoPlay", false);
    await setSetting("translate", false); await openFile(smallPdf("small.pdf", "This is page")); check(S.doc && S.doc.pages === 5, "the PDF is not open: " + el("toast").textContent);
    await el("bookmarkBtn").onclick(); const rows = () => [...document.querySelectorAll("#bookmarkList button")].map(b => b.textContent);
    check(rows().length === 2 && /The well/.test(rows()[0]) && /۲/.test(rows()[0]) && /The rain/.test(rows()[1]) && /۴/.test(rows()[1]), "in the bookmarks: " + el("bookmarkList").textContent);
    check(!el("outlineTitle").hidden, "the list has no title"); document.querySelectorAll("#bookmarkList button")[1].click(); await until(() => S.page === 4 && el("bookmarkPanel").hidden, "its page");
    const c = await loadChapters(); check(c.fromOutline && c.list.map(x => x.page + x.title).join() === "2The well,4The rain", "the chapters: " + JSON.stringify(c.list));
    await openToc(false); check(/The well/.test(el("tocList").textContent), "the list of chapters: " + el("tocList").textContent); khanaBack(); await setSetting("translate", true);
  });

  test("while a book is being opened nothing else is opened over it, and «بستن» ends it", async () => {
    await home(); await setSetting("autoPlay", false);
    const file = new File([await (await api("/books/samad-05.pdf")).blob()], "کتاب.pdf", { type: "application/pdf" }), real = window.fetch; let go = null;
    window.fetch = (u, x) => /\/api\/open_layout/.test(u) ? new Promise(ok => { go = () => ok(real(u, x)); }) : real(u, x);
    try {
      let opening = openFile(file); await until(() => go, "the book is at its last step");
      for (const [what, other] of [["a help card", () => document.querySelector("#helpPanel .guide-listen").click()], ["a typed text", () => { el("typeText").value = "سلام."; el("typeRead").click(); }], ["another file", () => openFile(new File(["سلام."], "دیگر.txt"))]]) {
        el("toast").hidden = true; other(); await wait(150); check(!S.doc && S.opening, what + " is opened over it"); check(!el("toast").hidden && /صبر کنید/.test(el("toast").textContent), what + ": it is not said to wait");
      }
      el("typeText").value = ""; go(); await opening; check(S.doc && S.doc.engine === "pdfjs" && !S.opening, "the book is not open");
      check((await pdfCall({ op: "render", pdf: S.doc.pdf, n: 1, width: 300 })) instanceof Blob, "its pages cannot be drawn");
      // the same, with the book before it shut by «بستن» at that moment
      go = null; opening = openFile(file); await until(() => go, "again at its last step"); closeCurrentDoc(); go(); await opening; await closing;
      check(!S.doc && !S.opening && shown(el("welcome")), "a book whose reader is gone is open"); check(/متوقف/.test(el("toast").textContent), "it says: " + el("toast").textContent);
      window.fetch = real; await openFile(file); check(S.doc && S.paras.length, "afterwards no book opens");
      // one of the recent books: its copy is read first, and from the touch on it is being opened
      closeCurrentDoc(); let give = null; window.fetch = (u, x) => /\/api\/recent_book\?/.test(u) ? new Promise(ok => { give = () => ok(new Response(file)); }) : real(u, x);
      const recent = openRecent({ key: "b1", name: "کتاب.pdf" }); await until(() => give, "its copy is asked for"); check(S.opening && el("welcomeOpen").disabled, "nothing shows that a recent book is being opened");
      el("toast").hidden = true; await openFile(new File(["سلام."], "دیگر.txt")); check(!S.doc && /صبر کنید/.test(el("toast").textContent), "another is opened over a recent book");
      give(); await recent; check(S.doc && S.doc.engine === "pdfjs" && !S.opening, "the recent book is not open");
    } finally { window.fetch = real; }
  });

  test("a file that takes long to open from the start page can be given up, and another opens after it", async () => {
    await setSetting("autoPlay", false);
    const pdf = new File([await (await api("/books/samad-05.pdf")).blob()], "کند.pdf", { type: "application/pdf" }), text = name => new File(["باران بند آمد."], name, { type: "text/plain" }), real = window.fetch;
    for (const [file, path] of [[pdf, /\/api\/open_layout/], [text("کند.txt"), /\/api\/open\?/]]) {
      await home(); let go = null; check(!shown(el("openCancel")), "it stands there with nothing being opened");
      window.fetch = (u, x) => !go && path.test(u) ? new Promise(ok => { go = () => ok(real(u, x)); }) : real(u, x);
      try {
        const opening = openFile(file); await until(() => go && shown(el("openCancel")), "the button to give up " + file.name, 30000);
        el("openCancel").scrollIntoView({ block: "center" }); fits(el("openCancel"), "the button to give up"); await tap("openCancel"); await opening;
        check(!S.doc && !S.opening && shown(el("welcome")) && !shown(el("openCancel")) && !el("welcomeOpen").disabled, file.name + " is not given up"); check(/لغو/.test(el("toast").textContent), "it says: " + el("toast").textContent);
        // (the core still makes the first one: the next waits for it, and is the one that stays)
        const next = openFile(text("بعدی.txt")); await wait(150); go(); await next; await closing; await wait(300);
        check(S.doc && S.doc.name === "بعدی.txt" && S.paras.length, "the next file is not open"); pageCache.clear(); await loadPage(1); check(/باران/.test(S.paras.join(" ")), "the core has let the next file go: " + el("textView").textContent.slice(0, 90));
      } finally { window.fetch = real; }
    }
  });
  test("the page goes on while the picture of a JPEG 2000 scan is made", async () => {
    await home(); await setSetting("autoPlay", false); await openFile(new File([await (await api("/books/samad-34.pdf")).blob()], "اسکن.pdf", { type: "application/pdf" }));
    let last = performance.now(), longest = 0; const clock = setInterval(() => { const t = performance.now(); longest = Math.max(longest, t - last); last = t; }, 10);
    try { for (const n of [1, 2, 3, 4]) check((await pdfCall({ op: "render", pdf: S.doc.pdf, n, width: 900 })) instanceof Blob, "page " + n + " is not drawn"); } finally { clearInterval(clock); }
    check(longest < (document.documentElement.classList.contains("android-reader") ? 900 : 300), `the page stood still for ${Math.round(longest)} ms`);
  });
  test("a scan of the shelf is read from its checked text, and its lines have places on the page", async () => {
    await home(); await setSetting("autoPlay", false); await openFile(new File([await (await api("/books/samad-30.pdf")).blob()], "شش مقاله درباره‌ی شناخت و تاریخ.pdf", { type: "application/pdf" }));
    check(S.doc && S.doc.pages === 110 && !S.doc.scanned, "it is taken for a scan to be recognised: " + JSON.stringify({ pages: S.doc.pages, scanned: S.doc.scanned, name: [...S.doc.name].map(c => c.charCodeAt(0).toString(16)).join(" ") }));
    const text = (await getParas(53)).join(" "); check(/آگنوستیک/.test(text) && /لاادری/.test(text), "page 53 is not the checked text: " + text.slice(0, 120));
    const places = pdfBoxes.get(`${S.doc.id}|53`); check(places && places.lineOnly && places.lines.length > 15, "the lines of page 53 have no places");
  });
  test("the years of Samad's life stand on the shelf with their source, and every entry is a paragraph of its own", async () => {
    const title = "سالشمار صمد بهرنگی", file = "friend-03.pdf", books = [...SHELF, ...FRIENDS].flatMap(y => y[1]);
    check(books.some(b => b[0] === title && b[1] === file && b[2] === 8) && /nashr\.de/.test(SOURCES[file]), "it is not on the shelf, or its source is not told");
    const said = el("shelfOpen2").getAttribute("aria-label").match(/[۰-۹]+/)[0]; check(said === fa(books.length), `the button says ${said} books, and there are ${fa(books.length)}`);
    await home(); await setSetting("autoPlay", false); await openFile(new File([await (await api("/books/" + file)).blob()], title + ".pdf", { type: "application/pdf" }));
    check(S.doc && S.doc.pages === 8 && !S.doc.scanned, JSON.stringify(S.doc && { pages: S.doc.pages, scanned: S.doc.scanned }));
    const paras = []; for (let n = 2; n <= 8; n++) paras.push(...await getParas(n));
    const years = paras.filter(p => /^۱۳[۰-۹]{2}:/.test(p)), inside = paras.filter(p => /\S.*۱۳[۰-۹]{2}:/.test(p));
    check(years.length === 29 && !inside.length, `${years.length} entries; years inside a paragraph: ${inside.map(p => p.slice(0, 60)).join(" ¶ ")}`);
    check(/^۱۳۱۸: ۲ تیر ماه، تولد در تبریز/.test(years[0]) && years.every(p => /[.»]$/.test(p)), "an entry is cut: " + years.filter(p => !/[.»]$/.test(p)).join(" ¶ "));
  });
  test("«کندوکاو» begins with Samad's own words: no foreword by another, and the typist is not named", async () => {
    const title = "کندوکاو در مسائل تربیتی ایران", file = "samad-33.pdf";
    check(SHELF.flatMap(y => y[1]).some(b => b[0] === title && b[1] === file && b[2] === 116), "the shelf does not say 116 pages");
    await home(); await setSetting("autoPlay", false); await openFile(new File([await (await api("/books/" + file)).blob()], title + ".pdf", { type: "application/pdf" }));
    check(S.doc && S.doc.pages === 116 && !S.doc.scanned, JSON.stringify(S.doc && { pages: S.doc.pages, scanned: S.doc.scanned }));
    const text = {}; for (const n of [2, 3, 4, 116]) text[n] = (await getParas(n)).join(" ¶ ");
    check(/مدخل/.test(text[2]) && /زیر میکروسکوپ/.test(text[2]) && /مدخل[^آ-ی]+چندی است/.test(text[3]) && /پالاندوز/.test(text[116]), "a page is not what it should be: " + JSON.stringify(text).slice(0, 600));
    check(!/یاشار|آذری(?!با)|yashar|پیش.?گفتار/i.test(Object.values(text).join(" ")), "the foreword or the name is still there: " + text[2] + text[116]);
  });
  test("the verse books of the shelf are read by the stanza, each line found on its page", async () => {
    for (const [title, file, pages, n, word] of [["متل‌ها و چیستان‌ها", "samad-43.pdf", 57, 3, /سیبکم/], ["پاره‌پاره", "samad-44.pdf", 107, 4, /بره‌ی احمق/]]) {
      await home(); await setSetting("autoPlay", false); await openFile(new File([await (await api("/books/" + file)).blob()], title + ".pdf", { type: "application/pdf" }));
      check(SHELF.flatMap(y => y[1]).some(b => b[0] === title && b[1] === file && b[2] === pages) && SOURCES[file], title + " is not on the shelf, or its source is not told");
      check(S.doc && S.doc.pages === pages && !S.doc.scanned, title + ": " + JSON.stringify({ pages: S.doc.pages, scanned: S.doc.scanned }));
      goToPage(n); await until(() => S.page === n && S.paras.some(p => word.test(p)), "the text of page " + n, 30000);
      // (a stanza is one paragraph, though each line of verse stands on a line of its own)
      check(S.paras.some(p => p.split(/[،؛.؟!]/).length > 3), "the verses are read line by line: " + S.paras.join(" ¶ ").slice(0, 160));
      await until(() => ensurePdfBoxes(n), "the places of the words", 20000); const box = ensurePdfBoxes(n); clearPageLiveHighlight(true); let last = -1;
      S.paras.forEach((p, i) => { for (const m of p.matchAll(/[^.؟!؛،:]+[.؟!؛،:]*/g)) { if ((m[0].match(/[آ-ی]{2,}/g) || []).length < 3) continue; const at = planSentenceOnPdf(box, n, i, m.index, m.index + m[0].length, m[0]); check(!at.translated && at.startLine >= last, `${title}, page ${n}: «${m[0]}» is not found on its line`); last = at.startLine; } });
    }
  });

  /* ---------------- reading aloud ---------------- */
  if (options.reading !== false) test("reading starts, pauses, goes on, moves a sentence and stops", async () => {
    await book(3); setSetting("readAhead", "now"); setSetting("eachPage", false);
    await tap("play"); await until(() => reader.active, "reading");
    await until(() => document.querySelector("#textView .now, #textView .w.now, #textView .reading"), "the word being said is marked", 180000); // (GitHub's small Mac loads three voices at once)
    check(el("play").getAttribute("aria-label").includes("مکث"), "the button does not say «pause»");
    whole(el("docTools")); fits(el("docTools"), "the player");
    const at = () => { const c = currentPiece(); return c ? c.p * 10000 + (c.start || 0) : -1; }, a = at();
    await dock("sentNext"); whole(el("docTools")); fits(el("docTools"), "the player with its panel");
    await tap("sentNext"); await until(() => at() > a, "the next sentence", 60000);
    await tap("play"); await until(() => reader.paused, "paused"); await tap("play"); await until(() => reader.active && !reader.paused, "going on");
    check(shown(el("stepBack")) && shown(el("stepFwd")) && !shown(el("barNext")), "while reading the bar goes 15 seconds back and on");
    await dock("stop"); await tap("stop"); await until(() => !reader.active, "stopped"); check(el("stop").disabled, "«stop» stays on");
    check(shown(el("barNext")) && !shown(el("stepFwd")), "the bar turns pages again");
  });
  /* ---------------- one book after another, and each sentence several times ---------------- */
  const named = (name, text) => new File([text], name + ".txt", { type: "text/plain" });
  const inList = () => playlistItems().map(playlistName).join("، ");
  async function emptyList() { S.settings.playlist = []; savePlaylist(); await keepPlaylistCopies(); }
  test("the listening list: books are put in, moved, taken out, and kept in the app", async () => {
    await book(3); await emptyList(); const own = S.doc.name.replace(".txt", "");
    try {
      check(!shown(el("playlistOpen2")), "an empty list is on the first page");
      await menu("bookTools"); await tap("playlistPut"); await until(() => playlistItems().length === 1, "the open book is in the list"); same(inList(), own, "the list");
      await menu("bookTools"); check(!shown(el("playlistPut")), "a book of the list can be put in again"); khanaBack();
      await menu("moreTools"); await tap("playlistBtn"); await until(() => !el("playlistPanel").hidden, "the window");
      if (!el("playlistShelf").open) await tap(el("playlistShelf").querySelector("summary"));
      for (const file of ["samad-20.pdf", "samad-14.pdf"]) await tap(el("playlistShelfBooks").querySelector(`[value="${file}"]`).closest("label"), file);
      await until(() => playlistItems().length === 3, "three books"); same(inList(), own + "، گرگ و گوسفند، عادت", "the order");
      const row = n => el("playlistItems").children[n], press = (n, what) => tap(row(n).querySelector(`[data-act=${what}]`));
      check(row(0).querySelector("[data-act=up]").disabled && row(2).querySelector("[data-act=down]").disabled, "the ends can be moved out of the list");
      await press(0, "down"); same(inList(), `گرگ و گوسفند، ${own}، عادت`, "one down"); check(document.activeElement === row(1).querySelector("[data-act=down]"), "the keyboard does not stay with the book");
      await press(2, "up"); await press(1, "up"); same(inList(), `عادت، گرگ و گوسفند، ${own}`, "to the top"); check(row(0).contains(document.activeElement), "the keyboard is lost at the top");
      whole(el("playlistPanel")); fits(el("playlistPanel").firstElementChild, "the window"); noSideScroll("the list");
      const body = el("playlistPanel").firstElementChild; check(body.scrollWidth <= body.clientWidth + 1, "the list is wider than its window");
      // kept: in the settings, and the reader's own file as a copy
      await until(async () => (await jget("/api/init")).settings.playlist.length === 3, "the list is kept"); const key = playlistItems()[2].k;
      same((await jget("/api/recent?of=playlist")).keys.join(), key, "the copies");
      await press(2, "del"); await until(async () => !(await jget("/api/recent?of=playlist")).keys.length, "its copy is removed"); same(inList(), "عادت، گرگ و گوسفند", "one taken out");
      check(row(1).contains(document.activeElement), "the keyboard is lost after one is taken out");
      await shut("playlistPanel"); await home(); await tap("playlistOpen2"); await until(() => !el("playlistPanel").hidden, "from the first page");
      await tap("playlistClear"); await wait(450); await tap(document.querySelector(".confirm-yes")); await until(() => !playlistItems().length && shown(el("playlistEmpty")), "emptied"); await shut("playlistPanel");
      check(!shown(el("playlistOpen2")), "an empty list stays on the first page");
      // a file whose copy is gone is not promised any longer
      S.settings.playlist = [{ k: "b7", n: "رفته.txt" }, { k: "samad-14.pdf" }]; savePlaylist(); await checkPlaylistCopies(); same(inList(), "عادت", "without its copy"); check(/برداشته شد/.test(el("toast").textContent), "nothing is said of it");
    } finally { await emptyList(); el("playlistPanel").hidden = true; }
  });
  // (the sound is stood in for by a moment of quiet: what is read, and in which order, is what counts)
  async function withQuiet(seconds, run) {
    const real = window.fetch, said = [];
    window.fetch = (u, x) => /\/api\/tts(\?|$)/.test(u) ? (said.push(JSON.parse(x.body).text), Promise.resolve(quiet(seconds))) : real(u, x);
    bufCache.clear();
    try { return await run(said); } finally { stopReading(); window.fetch = real; bufCache.clear(); }
  }
  if (options.reading !== false && !phone) test("a book of the list ends, and the next begins by itself; one that is gone is passed over; after the last it ends", async () => {
    await home(); await emptyList(); await setSetting("autoPlay", false); const mine = Date.now();
    try { await withQuiet(0.25, async () => {
      const files = ["یک", "دو", "سه"].map(n => named(`${n} ${mine}`, `داستان ${n} اینجاست. تمام شد.`));
      for (const f of files) check(await addToPlaylist(fileKey(f), f), "not added");
      S.settings.playlist.splice(1, 0, { k: "b7", n: "رفته.txt" }); savePlaylist();
      const order = []; const watch = setInterval(() => { const n = reader.active && S.doc ? S.doc.name.split(" ")[0] : ""; if (n && order[order.length - 1] !== n) order.push(n); }, 20);
      try {
        openPlaylist(); await tap("playlistStart"); check(el("playlistPanel").hidden, "the window stays over the book");
        await until(() => playlistItems().filter(x => x.h).length === 3 && !reader.active && !playlist.going, "the whole list", 40000);
      } finally { clearInterval(watch); }
      same(order.join(), "یک,دو,سه", "the books read"); check(/همه‌ی کتاب‌های فهرست/.test(el("toast").textContent), "the end of the list is not said");
      // a book that is not in the list ends as before; and with «read on» off nothing follows
      await openFile(named("بیرون " + mine, "این کتاب در فهرست نیست.")); readFrom(0); await until(() => !reader.active, "its end", 15000); await wait(300); check(S.doc.name.startsWith("بیرون") && !reader.active, "a book outside the list is followed by another");
      await setSetting("autoNext", false); for (const x of playlistItems()) delete x.h;
      await readFromPlaylist(playlistItems()[0].k); await until(() => !reader.active, "the end of the first", 15000); await wait(300); check(S.doc.name.startsWith("یک") && !reader.active, "it goes on though «read on» is off");
      await setSetting("autoNext", true);
      // stopped by the reader: nothing follows
      await readFromPlaylist(playlistItems()[0].k); stopReading(); await wait(500); check(S.doc.name.startsWith("یک") && !reader.active, "a stop begins the next book");
    }); } finally { await setSetting("autoNext", true); await emptyList(); }
  });
  if (options.reading !== false && !phone) test("each sentence is said as often as asked, with the rest after each; off, everything is as before", async () => {
    await book(3); const plain = piecesFor(1, S.paras, 0), long = ["باران آرام می‌بارید، " + "و پرنده‌ها روی شاخه‌ها نشسته بودند، ".repeat(7) + "تا شب شد. بعد خوابیدند."];
    try {
      same(JSON.stringify(plain).includes('"again"'), false, "repeated though it is off");
      el("repeatTimes").value = "3"; el("repeatTimes").dispatchEvent(new Event("change")); check(!el("repeatPauseRow").hidden, "the rest cannot be chosen");
      el("repeatPause").value = "1"; el("repeatPause").dispatchEvent(new Event("change")); same(S.settings.repeatTimes + "/" + S.settings.repeatPause, "3/1", "the settings");
      same(piecesFor(1, S.paras, 0).length, plain.length * 3, "pieces in all");
      const q = piecesFor(1, long, 0), first = q.filter(x => x.sentence === 0), parts = first.length / 3; check(parts > 1, "a long sentence is not cut");
      same(first.map(x => x.text).join("|"), Array(3).fill(first.slice(0, parts).map(x => x.text).join("|")).join("|"), "a long sentence is not said whole each time");
      // a change of the voice or the speed in the middle of a sentence begins again at its beginning
      same(againFrom(first[1]), 0, "the middle of a repeated sentence"); same(piecesFor(1, long, 0, againFrom(first[1])).filter(x => x.sentence === 0).length, first.length, "begun again, the sentence is not whole");
      await withQuiet(0.5, async said => {
        readFrom(0); await until(() => reader.queue.length > 4 && reader.queue[4].t1, "the first sentences", 15000); const t = reader.queue.slice(0, 5);
        same(t.slice(0, 3).map(x => x.text).join(), Array(3).fill(t[0].text).join(), "the first sentence three times"); check(t[3].text !== t[0].text, "a fourth time");
        for (let k = 1; k < 4; k++) { const gap = t[k].t0 - t[k - 1].t1; check(gap > 0.98 && gap < 2.2, `the rest before piece ${k} is ${gap.toFixed(2)} s`); }
        same(said.filter(x => x === t[0].text).length, 1, "the same sound is made again");
        setSetting("repeatPause", -1); stopReading(); readFrom(0); await until(() => reader.queue.length > 2 && reader.queue[2].t1, "the first sentence again", 15000);
        const gap = reader.queue[1].t0 - reader.queue[0].t1; check(gap > 0.45 && gap < 1, `as long as the sentence of half a second: ${gap.toFixed(2)} s`);
      });
      setSetting("repeatTimes", 1); same(JSON.stringify(piecesFor(1, S.paras, 0)), JSON.stringify(plain), "switched off, it is not as before"); same(againFrom(first[1]), first[1].start, "switched off, it begins at the sentence");
    } finally { await setSetting("repeatTimes", 1); await setSetting("repeatPause", 2); }
  });
  test("a sleep timer that the phone has started again is shown with its new time", async () => {
    await book(3); const android = document.documentElement.classList.contains("android-reader");
    if (!android) document.documentElement.classList.add("android-reader");
    const real = window.fetch; window.fetch = (u, x) => /\/api\/read_/.test(u) ? Promise.resolve(new Response("{}")) : real(u, x);
    try {
      setSleep(15); const left = () => Math.round((sleepTimer.end - Date.now()) / 1000); sleepTimer.setAt = 0; sleepTimer.end = Date.now() + 9000;
      syncNativeSleep({ sleepLeft: 8 }); check(left() <= 9, "the time left grows by itself"); el("toast").hidden = true;
      syncNativeSleep({ sleepLeft: 899 }); check(left() > 890, "after a shake the old time is shown"); check(shown(el("toast")) && /از نو/.test(el("toast").textContent), "it is not said");
      clearSleep(false); syncNativeSleep({ sleepLeft: 0 }); check(!sleepTimer.end, "a timer that is over comes back"); syncNativeSleep({ sleepLeft: 600 }); check(left() > 590 && sleepTimer.tick, "one started while the page was away is not shown");
    } finally { clearSleep(false); window.fetch = real; if (!android) document.documentElement.classList.remove("android-reader"); }
  });

  // (a slow phone takes seconds to make a sound: one that is no longer wanted stopped the book being read, or spoke over it)
  test("a sound that comes late is heard only if its window is still open and nothing else was begun", async () => {
    await home(); const real = window.fetch, play = HTMLMediaElement.prototype.play, start = AudioBufferSourceNode.prototype.start, held = []; let heard = 0, long = 0.2;
    window.fetch = async (u, x) => {
      if (/\/api\/library(\?|$)/.test(u)) return new Response(JSON.stringify({ ...await (await real(u, x)).json(), files: [{ name: "کتاب.mp3", bytes: 9000, created: 0, seconds: 3 }] }));
      return /\/api\/(tts|library_file)(\?|$)/.test(u) ? new Promise(go => held.push(() => go(quiet(long)))) : real(u, x);
    };
    HTMLMediaElement.prototype.play = async function () { heard++; }; AudioBufferSourceNode.prototype.start = function (...a) { heard++; return start.apply(this, a); };
    const SOUNDS = {
      "a voice's sample": ["voicePanel", () => { openPanel("voicePanel"); el("voicePanelCards").querySelector(".vc-play").click(); }],
      "a word": ["pronPanel", () => { openPronunciation("باران"); el("pronListen").click(); }],
      "a word pair": ["pairsPanel", () => { el("pairsBtn").onclick(); pairMode("hear"); el("pairsGo").click(); }],
      // (on a phone its own player plays the files)
      ...(phone ? {} : { "a sound file": ["libPanel", async () => { el("libBtn").onclick(); await until(() => el("libList").querySelector(".lib-play-btn"), "the file is in the list"); el("libList").querySelector(".lib-play-btn").click(); }] }),
    };
    // (every reading begins with stopReading, on a phone too)
    const MEANWHILE = { "nothing": [() => {}, 1], "its window shut": [id => shut(id), 0], "a book read": [() => stopReading(), 0] };
    try {
      for (const [what, [id, ask]] of Object.entries(SOUNDS)) for (const [meanwhile, [leave, times]] of Object.entries(MEANWHILE)) {
        ttsCache.clear(); pairBufs.clear(); held.length = 0; heard = 0;
        await ask(); await until(() => held.length, what + " is asked for"); await leave(id); held.splice(0).forEach(f => f()); await wait(250);
        same(heard, times, `${what}, meanwhile ${meanwhile}: heard`);
        if (!el(id).hidden) await shut(id); await until(() => !pr.busy, what + ": it is not over");
      }
      // being said, it ends with its window
      const stop = AudioBufferSourceNode.prototype.stop, pause = HTMLMediaElement.prototype.pause; let ended = 0; long = 6;
      AudioBufferSourceNode.prototype.stop = function (...a) { ended++; return stop.apply(this, a); }; HTMLMediaElement.prototype.pause = function () { ended++; return pause.call(this); };
      try {
        for (const [what, [id, ask]] of Object.entries(SOUNDS)) {
          ttsCache.clear(); pairBufs.clear(); heard = 0; await ask(); await until(() => held.length, what + " is asked for"); held.splice(0).forEach(f => f()); await until(() => heard, what + " is heard"); await wait(60);
          ended = 0; await shut(id); await until(() => ended > 0, what + " goes on with its window shut", 1500); await until(() => !pr.busy, what + ": it is not over", 1500);
        }
      } finally { AudioBufferSourceNode.prototype.stop = stop; HTMLMediaElement.prototype.pause = pause; long = 0.2; }
      // two asked for, one after the other: the last one
      openPanel("voicePanel"); const two = [...el("voicePanelCards").querySelectorAll(".vc-play")].slice(0, 2);
      if (two.length === 2) { ttsCache.clear(); heard = 0; two.forEach(b => b.click()); await until(() => held.length === 2, "both are asked for"); held.splice(0).forEach(f => f()); await wait(250); same(heard, 1, "of two samples heard"); check(two.every(b => !b.disabled && b.textContent === "▶"), "a button stays off"); }
      await shut("voicePanel");
    } finally { window.fetch = real; HTMLMediaElement.prototype.play = play; AudioBufferSourceNode.prototype.start = start; ttsCache.clear(); pairBufs.clear(); }
  });
  test("the bookmarks opened, and the book shut at that moment: nothing is said, and nothing fails", async () => {
    await book(); const real = window.fetch; let go = null; window.fetch = (u, x) => /\/api\/marks\?/.test(u) && !go ? new Promise(ok => { go = () => ok(real(u, x)); }) : real(u, x);
    try { const list = openMarks(); await until(() => go, "the bookmarks are asked for"); el("toast").hidden = true; closeCurrentDoc(false, ""); go(); await list; check(el("toast").hidden, "it says: " + el("toast").textContent); check(!errors.length, errors.join("; ")); }
    finally { window.fetch = real; }
  });
  // a quiet sound in the voice's place, at once: for what is not about the voice
  function quiet(seconds) {
    const n = Math.round(seconds * 24000), v = new DataView(new ArrayBuffer(44 + 2 * n)), put = (at, s) => [...s].forEach((c, i) => v.setUint8(at + i, c.charCodeAt(0)));
    put(0, "RIFF"); v.setUint32(4, 36 + 2 * n, true); put(8, "WAVEfmt "); v.setUint32(16, 16, true); v.setUint16(20, 1, true); v.setUint16(22, 1, true); v.setUint32(24, 24000, true); v.setUint32(28, 48000, true); v.setUint16(32, 2, true); v.setUint16(34, 16, true); put(36, "data"); v.setUint32(40, 2 * n, true);
    return new Response(v.buffer, { headers: { "Content-Type": "audio/wav" } });
  }
  // (on a phone the reading service does the jumps)
  if (options.reading !== false && !phone) test("a jump still waiting for its page is dropped when the reading stops, the book is shut or another is opened", async () => {
    const real = window.fetch, was = S.settings.backStep, held = []; let hold = "";
    window.fetch = (u, x) => /\/api\/tts(\?|$)/.test(u) ? Promise.resolve(quiet(6)) : hold && /\/api\/(page|chapters)\?/.test(u) && new URLSearchParams(u.split("?")[1]).get("doc") === hold ? new Promise(go => held.push(() => go(real(u, x)))) : real(u, x);
    const JUMPS = { "15 seconds on": [15, () => stepFwd()], "a paragraph on": [-1, () => stepFwd()], "a page on": [-2, () => stepFwd()], "a chapter on": [-3, () => stepFwd()], "the next sentence": [15, () => skipSentence(1)] };
    const LEAVES = { "the reading stops": () => stopReading(), "the book is shut": () => closeCurrentDoc(true), "another book is opened": async () => { await openFile(new File(["کتاب دیگر.\n\nیک بند کوتاه."], `دیگر ${Date.now()}.txt`)); } };
    // (no page turned by itself: only the jump asks for the next page)
    await setSetting("autoNext", false);
    try {
      for (const [jump, [step, go]] of Object.entries(JUMPS)) for (const [leaves, leave] of Object.entries(LEAVES)) for (const at of [false, true]) {
        const what = `${jump}, then ${at ? "at once " : ""}${leaves}`;
        await book(3); await setSetting("backStep", step); el("toast").hidden = true; held.length = 0; hold = String(S.doc.id);
        const p = S.paras.length - 1; readFrom(p, spokenSentences(S.paras[p]).pop().start); await until(() => reader.playing.length, "it is read", 8000);
        go(); if (!at) await until(() => held.length, what + ": the jump asks for its page", 4000); await leave(); hold = ""; held.forEach(f => f()); await wait(120);
        check(!reader.active, what + ": something is read"); same(S.page, 1, what + ": the page");
        check(el("toast").hidden || !/[A-Za-z]{3}/.test(el("toast").textContent), `${what}: the reader is told «${el("toast").textContent}»`);
        check(!errors.length, what + ": " + errors.join("; "));
      }
    } finally { window.fetch = real; await setSetting("backStep", was); await setSetting("autoNext", true); }
  });
  // (there «again» and «next» are mostly pressed; what counted was the last sentence prepared, up to 45 seconds further on)
  if (options.reading !== false && !phone) test("in the pause after a sentence the one just heard counts: for «again», «next», and the place that is kept", async () => {
    const real = window.fetch, was = S.settings.sentencePause; window.fetch = (u, x) => /\/api\/tts(\?|$)/.test(u) ? Promise.resolve(quiet(1)) : real(u, x);
    try {
      await book(3); await setSetting("sentencePause", "xlong");
      for (const way of [0, 1]) {
        readFrom(1, 0); let last, next;
        await until(() => { const now = actx.currentTime, all = heard.filter(h => h.doc === S.doc && h.run === reader.run), k = all.findLastIndex(h => h.t0 <= now); last = all[k]; next = all[k + 1]; return k > 0 && all.length > k + 4 && now > last.t1 + 0.05 && now < next.t0 - 0.2; }, "a pause between two sentences", 20000);
        const run = reader.run; rememberPlace(); const kept = S.settings.positions[S.doc.placeKey]; skipSentence(way);
        same(`${kept.page}/${kept.p}`, `${last.page}/${last.p}`, "the place kept in the pause");
        await until(() => reader.run !== run && reader.queue.length, "the jump", 8000); const to = reader.queue[0];
        check(way ? textOrder(to, last) > 0 && textOrder(to, next) <= 0 : textOrder(to, last) === 0, `«${way ? "next" : "again"}» after the sentence at ${last.page}/${last.p}/${last.start} (then comes ${next.page}/${next.p}/${next.start}) goes to ${to.page}/${to.p}/${to.start}`);
        stopReading();
      }
    } finally { window.fetch = real; await setSetting("sentencePause", was); }
  });
  if (options.reading !== false && !phone) test("reading starts with a short phrase, so that the sound comes sooner; the other sentences stay whole", async () => {
    const first = "پیرزن صبح تا شام پشت چرخ پشم‌ریسی‌اش می‌نشست، پشم می‌رشت و آواز می‌خواند، و پسرش هم در کوچه با بچه‌های همسایه بازی می‌کرد.";
    const second = "یک روز که هوا خیلی سرد بود و برف می‌بارید، ص. بهرنگی به آن ده آمد، در زد و گفت که راهش را گم کرده‌است.";
    const real = window.fetch, was = S.settings.smoothBuffer; window.fetch = (u, x) => /\/api\/tts(\?|$)/.test(u) ? Promise.resolve(quiet(1)) : real(u, x);
    try {
      await home(); await openFile(new File([first + " " + second], "آغاز.txt", { type: "text/plain" })); await until(() => S.doc && S.paras.length, "the text");
      const p = S.paras[0], pieces = () => reader.queue.filter(q => q.p === 0), cut = p.indexOf("یک روز");
      readFrom(0); await until(() => reader.playing.length, "it is read", 8000);
      const [one, two, ...rest] = pieces(); stopReading();
      check(one.start === 0 && one.text.length >= 30 && one.text.length < 70 && one.text.endsWith("،"), "the first phrase: " + one.text);
      check(two.start === one.end && two.end <= cut && [one, two, ...rest].every(q => p.slice(q.start, q.end).trim() === q.text), "the phrases are the text itself: " + JSON.stringify([one, two, ...rest].map(q => q.text)));
      const later = rest.filter(q => q.start >= cut);
      check(later.length === 1 && later[0].text === second, "the second sentence is whole, with the initial in it: " + JSON.stringify(later.map(q => q.text)));
      readFrom(0, two.start); await until(() => reader.playing.length, "it is read from the second phrase", 8000); same(reader.queue[0].start, two.start, "from the second phrase on"); stopReading();
      await setSetting("smoothBuffer", "extra"); readFrom(0); await until(() => reader.queue.length, "it is read", 8000); same(pieces()[0].text, first, "whole, when more is made ready first"); stopReading();
    } finally { stopReading(); window.fetch = real; await setSetting("smoothBuffer", was || "normal"); }
  });
  const TALE = ["پیرزن گفت: پسرم، برو از چشمه آب بیاور.", "پسر گفت: چشم، ننه جان. حالا می‌روم. زود برمی‌گردم.", "پسر کوزه را برداشت و راه افتاد. سر راه گرگی دید.", "گرگ پرسید: «کجا می‌روی؟» و جلوتر آمد.", "صدای باد می‌آمد."];
  test("the characters of a story: the switch is off at first, and the core says who speaks", async () => {
    await home(); same(!!S.settings.castVoices, false, "off at first"); same(!!S.settings.exportCastVoices, false, "off at first for sound files");
    await openFile(new File([TALE.join("\n\n")], "قصه.txt", { type: "text/plain" })); await until(() => S.doc && S.paras.length === 5, "the text");
    const pieces = () => piecesFor(S.page, S.paras, 0), plain = pieces();
    check(plain.every(q => !q.near.voice), "with the switch off every piece is the narrator's");
    await findCast(S.page, S.paras); same(JSON.stringify(pieces()), JSON.stringify(plain), "asked with the switch off");
    try {
      await menu("moreTools"); await tap("settingsBtn"); await tap([...el("setTabs").querySelectorAll("button")].find(b => b.dataset.tab === "reading"));
      const box = el("castVoices"); await until(() => shown(box), "the switch is seen"); await tap(box);
      check(S.settings.castVoices && box.checked, "switched on");
      await findCast(S.page, S.paras); const cast = pieces(), narrator = S.settings.voice;
      check(cast.every(q => S.paras[q.p].slice(q.start, q.end).trim() === q.text), "each piece is the text itself");
      same(cast.map(q => q.text).join(" "), plain.map(q => q.text).join(" "), "no word is lost");
      const of = w => { const q = cast.find(x => x.text.includes(w)); return q && (q.near.voice || narrator); };
      const old = of("چشمه آب"), boy = of("زود برمی‌گردم"), wolf = of("کجا می‌روی");
      check(old !== narrator && boy !== narrator && wolf !== narrator && old !== boy && boy !== wolf, "voices: " + [narrator, old, boy, wolf]);
      for (const w of ["پیرزن گفت", "پسر گفت", "راه افتاد", "و جلوتر آمد", "صدای باد"]) same(of(w), narrator, "the narrator's: " + w);
      check(cast.every(q => S.paras[q.p].slice(0, q.start) === q.near.before.split("\n").pop() && q.near.after.startsWith(S.paras[q.p].slice(q.end))), "the words around each piece are sent with it");
    } finally { await setSetting("castVoices", false); await home(); }
  });
  if (options.reading !== false && !phone) test("the characters of a story are asked for in their own voices while it is read", async () => {
    const real = window.fetch, asked = [];
    window.fetch = (u, x) => { if (!/\/api\/tts(\?|$)/.test(u)) return real(u, x); asked.push(JSON.parse(x.body)); return Promise.resolve(quiet(1)); };
    try {
      await home(); await openFile(new File([TALE.join("\n\n")], "قصه‌ی دیگر.txt", { type: "text/plain" })); await until(() => S.doc && S.paras.length === 5, "the text");
      const read = async () => { asked.length = 0; readFrom(0); await until(() => asked.some(q => q.text.includes("صدای باد")), "read to its end", 20000); stopReading(); return asked.slice(); };
      const one = await read(); check(one.every(q => q.voice === S.settings.voice), "off: one voice");
      await setSetting("castVoices", true); const many = await read();
      check(new Set(many.map(q => q.voice)).size >= 3, "on: " + many.map(q => q.voice + " " + q.text).join(" | "));
      check(many.every(q => typeof q.before === "string" && typeof q.after === "string") && many.some(q => q.before.endsWith("گرگ پرسید: ")), "the words around are sent");
      same(many.find(q => q.text.includes("پیرزن گفت")).voice, S.settings.voice, "the narrator");
      // switched off in the middle of the reading: one voice again
      readFrom(0); await until(() => reader.playing.length, "it is read", 8000); el("castVoices").checked = false; asked.length = 0; el("castVoices").onchange({ target: el("castVoices") });
      await until(() => asked.length && !reader.queue.some(q => q.near && q.near.voice), "one voice again", 20000); check(asked.every(q => q.voice === S.settings.voice), "off again");
    } finally { stopReading(); window.fetch = real; await setSetting("castVoices", false); }
  });
  test("a sound file has one voice, voices by turns, or the characters' own: one of the three", async () => {
    await home(); await openFile(new File([TALE.join("\n\n")], "قصه‌ی سوم.txt", { type: "text/plain" })); await until(() => S.doc && S.paras.length, "the text");
    // (not in `fetch`: Android sends what is asked apart from the address)
    const real = api; let body = null;
    api = (u, x) => { if (u !== "/api/mp3") return real(u, x); body = JSON.parse(x.body); return Promise.reject(new Error("آزمایش")); };
    try {
      await menu("bookTools"); await tap("mp3Btn"); await until(() => shown(el("castExport")), "the save window");
      await tap("castExport"); check(S.settings.exportCastVoices && !S.settings.exportMultiVoice && el("mp3Voice").textContent.includes("راوی"), "the characters' own");
      await tap("multiVoiceExport"); check(!el("castExport").checked && el("multiVoiceExport").checked, "by turns");
      await tap("castExport"); check(el("castExport").checked && !el("multiVoiceExport").checked && el("multiVoiceBox").hidden, "the characters' own again");
      await tap("mp3Start"); await until(() => body, "asked for"); check(body.cast === true && !body.voices.length && body.voice === S.settings.voice, JSON.stringify(body).slice(0, 300));
    } finally { api = real; await setSetting("exportCastVoices", false); await setSetting("exportMultiVoice", false); el("mp3").hidden = true; }
  });
  // (as on a phone, where the page can be turned while the service goes on reading: nothing is read here, only its place is told)
  test("another page on the screen than the one being read: a bookmark, and a word heard wrong, are of the sentence being read", async () => {
    await book(3); const said = S.paras[3]; await loadPage(2);
    try {
      Object.assign(reader, { active: true, paused: true, pageParas: undefined, nativePosition: { page: 1, para: 3, start: 0, end: 7 } }); pageCache.clear();
      await markHereNow(); check(marks.list.some(m => m.page === 1 && m.p === 3 && m.text && said.startsWith(m.text)), "the bookmark: " + JSON.stringify(marks.list) + " " + el("toast").textContent);
      pageCache.clear(); await openMisread(); const letters = s => s.replace(/[^\p{L}]/gu, ""), lines = [...el("misWords").children].map(line => letters(line.textContent));
      check(!el("misPanel").hidden && lines.some(l => l) && lines.every(l => letters(said).includes(l)), "the words: " + lines.join(" | "));
    } finally { Object.assign(reader, { active: false, paused: false, nativePosition: null }); el("misPanel").hidden = true; }
  });
  if (options.reading !== false) test("one page is made into a sound file, and the file is listed", async () => {
    await home(); await openFile(new File(["سلام. امروز هوا خوب است."], "کوتاه.txt", { type: "text/plain" })); await until(() => S.doc && S.paras.length, "the text");
    await menu("bookTools"); await tap("mp3Btn"); await tap("mp3Start");
    await until(() => shown(el("mp3Reveal")), "the file is made", 120000); await shut("mp3");
    const files = (await jget("/api/library")).files; check(files && files.length >= 1 && files[0].bytes !== 0, "no file in the list: " + JSON.stringify(files).slice(0, 200));
  });

  /* ---------------- easy to see, to press and to hear ---------------- */
  test("whatever is pressed has a fingertip's size and a Persian name", async () => {
    const bad = await everyScreen(hardToPress);
    await book(3); await wait(200); hardToPress(document.body).forEach(x => bad.add("open book: " + x)); document.adoptedStyleSheets = [];
    check(!bad.size, bad.size + ": " + [...bad].slice(0, 12).join("; "));
  });
  test("every writing stands out, in every colour of the page", async () => {
    const old = S.settings.theme, bad = new Set();
    try {
      for (const r of document.querySelectorAll("input[name=theme]")) {
        r.checked = true; r.onchange(); await wait(30);
        (await everyScreen(hardToReadWithMessages)).forEach(x => bad.add(r.value + ", " + x));
      }
      await book(3);
      // (with its menus open, and a warning said)
      const menus = [el("moreTools"), el("bookTools")], sleep = el("sleepMenu"); menus.forEach(m => { m.open = true; }); sleep.hidden = false; el("dockPanel").hidden = false;
      try {
        for (const r of document.querySelectorAll("input[name=theme]")) {
          r.checked = true; r.onchange(); await wait(60);
          for (const warn of [false, true]) { el("note").classList.toggle("warn", warn); hardToReadWithMessages(document.body).forEach(x => bad.add(r.value + ", open book: " + x)); }
        }
      } finally { menus.forEach(m => { m.open = false; }); sleep.hidden = true; el("dockPanel").hidden = true; el("note").classList.remove("warn"); }
    } finally { document.adoptedStyleSheets = []; await setSetting("theme", old); }
    check(!bad.size, bad.size + ": " + [...bad].slice(0, 12).join("; "));
  });
  test("the help begins with safety, and each card is short", async () => {
    await home(); await tap("welcomeHelp");
    const cards = [...el("helpPanel").querySelectorAll(".guide-card")], safe = cards.map(c => c.classList.contains("safety-card"));
    check(safe[0] && safe.lastIndexOf(true) < safe.indexOf(false), "the safety cards are not first");
    const long = cards.map(c => { const k = c.cloneNode(true); k.querySelectorAll("details > :not(summary), .guide-listen").forEach(x => x.remove()); return [nameOf(k.querySelector("h3")), k.textContent.replace(/\s+/g, " ").trim().length]; }).filter(c => c[1] > 480);
    same(long.join("; "), "", "long cards");
    // (a part that opens, by its name, and shut again)
    const d = el("helpPanel").querySelector(".guide-more"); await tap(d.querySelector("summary")); await until(() => d.open, "it opens"); d.open = false;
    await shut("helpPanel");
  });

  /* ---------------- windows shut, however they are shut ---------------- */
  const WAYS = { "×": id => shut(id), "a touch beside the window": id => el(id).click(), "Back": () => khanaBack(), "Escape": () => key("Escape") };
  // (a microphone made here, of a quiet tone: the real one is never asked for, and it can be seen whether it is still on; `slow`: the ms until
  // it is given. The Mac's test window has none at all, so the page is lent one)
  async function withMicrophone(run) {
    const lent = !navigator.mediaDevices, tracks = [], mic = { slow: 0, count: () => tracks.filter(t => t.readyState === "live").length, on: () => mic.count() > 0 };
    if (lent) Object.defineProperty(navigator, "mediaDevices", { configurable: true, value: {} });
    const devices = navigator.mediaDevices;
    const ctx = new (window.AudioContext || window.webkitAudioContext)();
    devices.getUserMedia = async () => {
      await wait(mic.slow);
      const out = ctx.createMediaStreamDestination(), tone = ctx.createOscillator(); tone.connect(out); tone.start(); tracks.push(...out.stream.getTracks()); mic.given = true; return out.stream;
    };
    try { return await run(mic); } finally { delete devices.getUserMedia; if (lent) delete navigator.mediaDevices; tracks.forEach(t => t.stop()); ctx.close(); }
  }
  async function voiceSettings() { await menu("moreTools"); await tap("settingsBtn"); await tap([...el("setTabs").querySelectorAll("button")].find(b => b.dataset.tab === "voice")); el("recBtn").closest("details").open = true; await until(() => shown(el("recBtn")), "the recording's button"); }
  // (some buttons are shown only where the app can write down speech: pressed here in any case)
  const EARS = {
    "the reader's own voice": ["settings", async () => { await voiceSettings(); await tap("recBtn"); }, () => rec || !el("recTime").hidden],
    "a dictation": ["typePanel", () => { openPanel("typePanel"); el("sttLive").click(); }, () => sttRec],
    "one word": ["pronPanel", () => { openPronunciation("باران"); el("pronMic").click(); }, () => voiceBusy],
    "the word pairs": ["pairsPanel", () => { el("pairsBtn").onclick(); pairMode("say"); el("pairsGo").click(); }, () => pr.busy],
    "the voice meter": ["voiceMeterPanel", () => { openPanel("voiceMeterPanel"); el("vmStart").click(); }, () => false],
  };
  for (const [what, [id, listen, busy]] of Object.entries(EARS)) test("a window that is shut shuts its microphone: " + what, async () => withMicrophone(async mic => {
    await home();
    for (const [way, close] of Object.entries(WAYS)) {
      await listen(); await until(() => mic.on(), "it listens"); await wait(150);
      await close(id); await until(() => el(id).hidden, way + " shuts the window");
      await until(() => !mic.on(), way + " leaves the microphone on", 2500); await until(() => !busy(), way + ": it is not over");
    }
    // shut while the microphone is still being asked for
    mic.slow = 400; mic.given = false; await listen(); await shut(id);
    await until(() => mic.given, "it is given"); await wait(300); check(!mic.on(), "a microphone given after the window was shut stays on"); await until(() => !busy(), "given late: it is not over");
  }));
  const TWICE = { "the reader's own voice": ["settings", "recBtn"], "a dictation": ["typePanel", "sttLive"], "the voice meter": ["voiceMeterPanel", "vmStart"], "one's own voice in the headphones": ["togetherPanel", "dafBtn"] };
  test("a microphone's button tapped twice opens one microphone, and none stays on", async () => withMicrophone(async mic => {
    await home(); mic.slow = 250;
    for (const [what, [id, button]] of Object.entries(TWICE)) {
      openPanel(id); el(button).click(); await wait(80); el(button).click();
      await until(() => mic.on(), what + ": it listens"); await wait(400); same(mic.count(), 1, what + ": microphones that are on");
      if (button === "dafBtn") el(button).click();  // (this one goes on with its window shut: one reads along with the book)
      await shut(id); await until(() => !mic.on(), what + ": one stays on", 2500);
    }
    // its window shut before it is given
    openPanel("togetherPanel"); mic.given = false; el("dafBtn").click(); await shut("togetherPanel"); await until(() => mic.given, "it is given"); await wait(200); check(!mic.on() && !together.daf, "one's own voice is heard with the window shut");
  }));
  test("the app left while the reader's own voice is recorded: the microphone goes off, and it says so", async () => withMicrophone(async mic => {
    await home(); await voiceSettings(); await tap("recBtn"); await until(() => rec && mic.on(), "it records");
    Object.defineProperty(document, "hidden", { configurable: true, get: () => true });
    try { document.dispatchEvent(new Event("visibilitychange")); await until(() => !mic.on() && !rec, "the microphone stays on", 2500); } finally { delete document.hidden; document.dispatchEvent(new Event("visibilitychange")); }
    check(/متوقف شد/.test(el("myStatus").textContent), "nothing is said of it: " + el("myStatus").textContent); await shut("settings");
  }));
  if (options.reading !== false) test("editing by voice: its microphone goes off when its button is pressed again, the book is shut or a window is opened", async () => withMicrophone(async mic => {
    const ends = { "its button": () => el("voiceBtn").onclick(), "the book shut": () => closeCurrentDoc(false, ""), "a window opened": () => openPanel("settings") };
    for (const [what, end] of Object.entries(ends)) {
      await book(3); el("voiceBtn").onclick(); await until(() => mic.on(), "it listens", 20000); await wait(150); end();
      await until(() => !mic.on(), what + ": the microphone stays on", 2500); await until(() => !voiceBusy, what + ": it is not over"); check(el("voiceStatus").hidden, what + ": the bubble stays");
      await wait(600); check(!mic.on(), what + ": the microphone goes on again");
      if (!el("settings").hidden) await shut("settings");
    }
    // ended while it is still speaking: it does not begin to listen
    await book(3); el("voiceBtn").onclick(); await wait(30); el("voiceBtn").onclick(); await until(() => !voiceBusy, "it ends", 20000); check(!mic.on(), "it listens all the same");
  }));
  // (the whole talk, with the answers given here instead of by a microphone: nothing is spoken and nothing is heard)
  test("editing by voice: «yes» changes the book, «no» changes nothing, and a talk that ends early leaves all as it was", async () => {
    const spoken = speakWait, heard = listenOnce, read = readFrom, said = []; let answers = [];
    speakWait = async m => { said.push(m); }; readFrom = () => {};
    listenOnce = async (ms, mode, quiet, opts) => { const a = answers.shift(); if (a === undefined) throw new Error("asked once too often: " + said.join(" | ")); if (a === "end") { el("voiceBtn").onclick(); check(opts.over(), "its button does not end it"); throw new Error("ended"); } return { text: "", cmd: null, yes: false, ...a }; };
    const talk = async (...a) => { answers = a; said.length = 0; await voiceEdit(); check(!voiceBusy && !answers.length, "it is not over: " + said.join(" | ")); };
    try {
      await book(3); const page = () => S.paras.join("\n"), was = page(), words = () => JSON.stringify(S.settings.lexicon || {}), lex = words(); check(was.includes("پیرمرد"), "the book's words: " + was);
      await talk({ cmd: "replace" }, { text: "پیرمرد" }, { text: "پیرزن" }, { text: "نه" }); same(page(), was, "after «no»");
      await talk({ cmd: "replace" }, { text: "پیرمرد" }, { text: "پیرزن" }, { yes: true }); same(page(), was.replaceAll("پیرمرد", "پیرزن"), "after «yes»");
      await el("edUndo").onclick(); await until(() => page() === was, "the old text");
      await talk({ text: "؟" }, { text: "؟" }); check(said.at(-1) === "متوجه نشدم.", "not understood: " + said.join(" | "));
      await talk({ cmd: "say" }, { text: "پیرمرد" }, { text: "پیرِمرد" }, { text: "نه" }); same(words(), lex, "the pronunciations after «no»");
      await talk({ cmd: "say" }, { text: "پیرمرد" }, { text: "پیرِمرد" }, "end"); same(words(), lex, "the pronunciations after a talk that ended early"); check(el("voiceStatus").hidden, "the bubble stays");
      await talk({ cmd: "say" }, { text: "پیرمرد" }, { text: "پیرِمرد" }, { yes: true }); check(words() !== lex, "the pronunciation is not kept"); await saveLexicon(JSON.parse(lex));
    } finally { speakWait = spoken; listenOnce = heard; readFrom = read; }
  });
  test("Back: «no» to a question, then the windows one by one, then nothing", async () => {
    await home(); openPanel("settings"); openPanel("helpPanel"); await wait(30);
    let said = "nothing"; askConfirm("آزمایش").then(v => { said = v; }); await wait(30);
    check(khanaBack(), "Back"); await until(() => said === false && !document.querySelector(".confirm-back"), "the question is answered «no»", 2500);
    // (a double tap on «حذف»: its second tap may land on «yes», which nobody can have read yet)
    said = null; askConfirm("آزمایش؟").then(a => { said = a; }); const yes = document.querySelector(".confirm-yes"); yes.click(); await wait(80); yes.click(); check(said === null && yes.isConnected, "a question is answered before it can be read");
    await wait(450); yes.click(); await until(() => said === true, "«yes», after a moment", 2500);
    check(!el("helpPanel").hidden && !el("settings").hidden, "the windows under the question were shut with it");
    check(khanaBack() && el("helpPanel").hidden && !el("settings").hidden, "the upper window alone"); await wait(30);
    check(khanaBack() && el("settings").hidden, "then the lower one"); check(!khanaBack(), "something is still open");
    // (at once, one after the other: as the app does before a file from another app opens)
    openPanel("settings"); openPanel("helpPanel"); let n = 0; while (khanaBack() && n < 9) n++; same(n, 2, "times Back shuts something");
  });
  if (options.reading !== false) test("a word's pronunciation shut without saving: the reading goes on, however it is shut", async () => {
    await book(3);
    for (const [way, close] of Object.entries(WAYS)) {
      await tap("play"); await until(() => reader.active && !reader.paused && currentPiece(), "it reads", 60000);
      openPronunciation("باران"); check(!reader.active && !el("pronPanel").hidden, "the window opens and the reading waits");
      await wait(50); await (way === "Escape" ? el("pronPanel").dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true })) : close("pronPanel"));
      await until(() => el("pronPanel").hidden, way + " shuts it"); await until(() => reader.active, way + ": the reading does not go on", 8000);
      await dock("stop"); await tap("stop"); await until(() => !reader.active, "stopped");
    }
  });

  /* ---------------- the lock ---------------- */
  // what the page still holds of a book: its writing, its names, and what stands in the boxes
  function left(words) {
    const found = [], ofTheScreen = document.getElementById("typeText");
    for (const e of document.body.querySelectorAll("*")) {
      if (/^(SCRIPT|STYLE)$/.test(e.tagName) || e === ofTheScreen) continue;
      const own = [...e.childNodes].filter(n => n.nodeType === 3).map(n => n.textContent).join(" ") + " " + ["title", "aria-label", "alt", "data-word", "placeholder"].map(k => e.getAttribute(k) || "").join(" ") + " " + (/^(INPUT|TEXTAREA)$/.test(e.tagName) ? e.value : "");
      const w = words.find(w => own.includes(w)); if (w) found.push(nameOf(e) + " holds «" + w + "»");
    }
    return found;
  }
  test("the lock: nothing of the book is left in the page under it, on, shut, a wrong word, the right one, off", async () => {
    await book(3);
    const name = S.doc.name.replace(/\.txt$/, ""), SECRET = [name, "پیرمرد", "نشانی‌ویژه", "گیوه‌ی پدر"];
    // every list and box that can hold something of the book is filled, as a reader fills them
    el("q").value = "پیرمرد"; el("q").dispatchEvent(new Event("input")); await addMark(1, S.paras[1]); await el("bookmarkBtn").onclick(); await openToc(false);
    openBookSearch(); el("bsQ").value = "پیرمرد"; await runBookSearch(); check(el("bsList").children.length > 0, "the search finds nothing");
    await jpost("/api/misread", { words: [{ word: "گیوه", text: "گیوه‌ی پدر کهنه بود." }] }); await openWords(); same(el("misList").children.length, 1, "misread words listed");
    openWordEditor("پیرمرد"); openPronunciation("پیرمرد"); announce(S.paras[1]); toast(S.paras[1]); el("continueName").textContent = name; el("recentList").innerHTML = "<li>" + name + "</li>";
    await wait(120); check(left(SECRET).length > 6, "the lists are not filled: " + left(SECRET).join("; "));
    for (let k = 0; k < 9 && khanaBack(); k++) await wait(20);
    await menu("moreTools"); await tap("settingsBtn");
    await tap([...el("setTabs").querySelectorAll("button")].find(b => b.dataset.tab === "safe"));
    await tap("lockOn"); el("lockNew").value = el("lockRep").value = "test-only-123"; await tap("lockFormOk"); await until(() => shown(el("lockNow")), "the lock is on", 30000);
    await tap("lockNow"); await until(() => document.body.classList.contains("locked") && shown(el("lockPw")), "the lock screen");
    let refused = false; try { const r = await fetch("/api/init", { headers: { "X-Khana-Token": TOKEN } }); refused = r.status === 423; } catch (e) {} check(refused, "the app still answers while locked");
    check(!reach(el("lockGo")), "the unlock button: " + reach(el("lockGo")));
    // (each part of the lock can be reached, with «forgot» open too, on a phone held sideways and in large letters)
    el("lockForgot").open = true;
    for (const id of ["lockReset", "lockTitle", "lockPw", "lockGo"]) { for (let k = 0; k < 20; k++) { el(id).scrollIntoView({ block: "center" }); await wait(60); if (!reach(el(id))) break; } check(!reach(el(id)), "the lock's " + id + " cannot be reached: " + reach(el(id))); }
    el("lockForgot").open = false;
    await wait(400); same(left(SECRET).join("; "), "", "what is left of the book under the lock");
    // (Enter held down is one try: it spent several of the five free ones at once)
    const real = window.fetch; let tries = 0; window.fetch = (u, x) => { if (/\/api\/unlock/.test(u)) tries++; return real(u, x); };
    try {
      el("lockPw").value = "wrong"; for (let k = 0; k < 5; k++) el("lockPw").dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true, repeat: k > 0 }));
      await until(() => el("lockErr").textContent && !el("lockGo").disabled, "«wrong»", 30000); same(tries, 1, "tries sent with Enter held down");
    } finally { window.fetch = real; }
    check(document.body.classList.contains("locked"), "a wrong password opens it");
    await until(async () => { el("lockPw").value = "test-only-123"; if (!el("lockGo").disabled) el("lockGo").click(); await wait(700); return !document.body.classList.contains("locked"); }, "the right password", 40000);
    // and all of it comes back
    await until(() => el("textView").textContent.includes("پیرمرد") && el("fileName").textContent.includes(name), "the book after the lock");
    await el("bookmarkBtn").onclick(); same(el("marksList").children.length, 1, "bookmarks after the lock"); await openWords(); same(el("misList").children.length, 1, "misread words after the lock");
    await jpost("/api/misread", { words: [] }); for (let k = 0; k < 9 && khanaBack(); k++) await wait(20);
    if (el("settings").hidden) { await menu("moreTools"); await tap("settingsBtn"); }
    await tap([...el("setTabs").querySelectorAll("button")].find(b => b.dataset.tab === "safe"));
    await tap("lockOff"); el("lockCur").value = "test-only-123"; await tap("lockFormOk"); await until(() => shown(el("lockOn")), "the lock is off", 30000); await shut("settings");
  });

  if (options.list) return T.map(t => t[0]);
  const out = [];
  for (const [name, run] of T) {
    if (options.only && !name.includes(options.only) || options.exact && name !== options.exact) continue;
    const t = performance.now(), before = errors.length, late = window.__late; let ok = true, detail = "";
    try { detail = (await run()) || ""; } catch (e) { ok = false; detail = String(e && e.message || e); }
    if (window.__late - late > 5) { ok = false; detail += ` sizes that never come to rest: ${window.__late - late} times`; }
    if (ok && errors.length > before) { ok = false; detail = "error in the page: " + errors.slice(before).join(" | ").slice(0, 400); }
    out.push({ name, ok, detail, ms: Math.round(performance.now() - t) });
    if (options.log) await options.log(out[out.length - 1]);
  }
  try { await home(); } catch (e) { /* (told above) */ }
  return out;
};
