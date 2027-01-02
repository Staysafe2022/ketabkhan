#!/usr/bin/env python3
"""The screen tests in the Android app, and what only the phone can show: the reading going on without the window, the system's buttons,
"open with", the "save as" screen, Back, turning, the lock on leaving, a voice sample in M4A, the page's process dying, closing the app.

  python3 -I tests/screens/android.py SERIAL [--apk FILE] [--only PART] [--shots DIR]
  python3 -I tests/screens/android.py SERIAL --apk FILE --update-from OLDER   (an update keeps what the reader has; both developer's builds)

SERIAL: a device that may be written to, best the emulator (emulator-5554). It needs a developer's build (KHANA_DEV=1 android/build.sh):
only that one lets a computer on the USB cable speak to its page. The app's data on that device is replaced. Nothing is installed on
the computer; Python's own library is enough. Exit code 0: every test passed."""
import argparse, base64, json, os, pathlib, re, socket, struct, subprocess, sys, tempfile, time, urllib.request, zipfile

HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parent.parent
APP = "org.khana.reader.next"
args = argparse.ArgumentParser()
args.add_argument("serial"); args.add_argument("--apk"); args.add_argument("--only", default=""); args.add_argument("--shots"); args.add_argument("--update-from")
A = args.parse_args()
ADB = os.environ.get("ADB") or os.path.expanduser("~/Library/Android/sdk/platform-tools/adb")
TMP = pathlib.Path(tempfile.mkdtemp(prefix="ketab-android-"))  # (not «khana-»: the app clears such temporary files when it starts)
PORT = int(os.environ.get("KHANA_TEST_PORT", 9477))   # (another one for each emulator tested at the same time)
LONGEST = 240  # seconds for one answer of the page: a page behind another window stands still, and would be waited for without end


def adb(*a, check=False, raw=False, timeout=300):
    r = subprocess.run([ADB, "-s", A.serial, *a], capture_output=True, timeout=timeout)
    if check and r.returncode: raise AssertionError(f"adb {a[0]}: {(r.stderr or r.stdout).decode('utf-8', 'replace').strip()[-300:]}")
    return r.stdout if raw else r.stdout.decode("utf-8", "replace").strip()


def sh(cmd, **k): return adb("shell", cmd, **k)


def until(test, what, seconds=20, every=0.3):
    end = time.time() + seconds
    while True:
        r = test()
        if r: return r
        if time.time() > end: raise AssertionError(f"not within {seconds} s: {what}")
        time.sleep(every)


class Page:
    """The app's page over its WebView's debugging socket (only a developer's build has one)."""
    def __init__(s):
        s.k = None

    def open(s, seconds=60):
        def tries():
            pid = sh(f"pidof {APP}").split()
            if not pid: return False
            adb("forward", f"tcp:{PORT}", f"localabstract:webview_devtools_remote_{pid[0]}")
            try:
                pages = [p for p in json.load(urllib.request.urlopen(f"http://127.0.0.1:{PORT}/json", timeout=5)) if p["type"] == "page" and "khana.invalid" in p["url"]]
            except (OSError, ValueError): return False
            return pages and pages[0]["webSocketDebuggerUrl"].split("/", 3)[3]
        path = until(tries, "the page", seconds, 0.5)
        s.k = socket.create_connection(("127.0.0.1", PORT), 20)
        s.k.settimeout(LONGEST)
        s.k.sendall(f"GET /{path} HTTP/1.1\r\nHost: 127.0.0.1:{PORT}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {base64.b64encode(os.urandom(16)).decode()}\r\nSec-WebSocket-Version: 13\r\n\r\n".encode())
        s.f = s.k.makefile("rb"); s.n = 0
        while s.f.readline().strip(): pass
        return s

    def call(s, method, **p):
        s.n += 1
        d, mask = json.dumps({"id": s.n, "method": method, "params": p}).encode(), os.urandom(4)
        size = bytes([128 | len(d)]) if len(d) < 126 else bytes([254]) + struct.pack(">H", len(d)) if len(d) < 65536 else bytes([255]) + struct.pack(">Q", len(d))
        s.k.sendall(b"\x81" + size + mask + bytes(b ^ mask[i & 3] for i, b in enumerate(d)))
        while True:
            buf = b""
            while True:
                a, b = s.f.read(2); n = b & 127
                if n == 126: n = struct.unpack(">H", s.f.read(2))[0]
                elif n == 127: n = struct.unpack(">Q", s.f.read(8))[0]
                buf += s.f.read(n)
                if a & 128: break
            r = json.loads(buf) if a & 15 in (0, 1) else {}
            if r.get("id") == s.n:
                if "error" in r: raise AssertionError(f"{method}: {r['error']}")
                return r["result"]

    def js(s, code):
        """The value of `return …`, brought over as JSON; an error in it is an error here."""
        r = s.call("Runtime.evaluate", expression="(async()=>{try{return JSON.stringify({v:await(async()=>{" + code + "})()})}catch(e){return JSON.stringify({e:String(e&&e.message||e)})}})()", awaitPromise=True, returnByValue=True)
        v = json.loads(r["result"].get("value") or json.dumps({"e": str(r.get("exceptionDetails"))[:300]}))
        if "e" in v: raise AssertionError("page: " + v["e"])
        return v.get("v")

    def shot(s, name):
        if A.shots:
            os.makedirs(A.shots, exist_ok=True)
            pathlib.Path(A.shots, name + ".png").write_bytes(base64.b64decode(s.call("Page.captureScreenshot", format="png")["data"]))


page = Page()


def ui():
    """What the system shows: [(text or description, (x, y))]."""
    x = adb("exec-out", "uiautomator", "dump", "/dev/tty")
    out = []
    for n in re.findall(r"<node[^>]*>", x):
        a = dict(re.findall(r'([a-z-]+)="([^"]*)"', n)); b = list(map(int, re.findall(r"\d+", a.get("bounds", "0 0 0 0"))))
        out.append((a.get("text") or a.get("content-desc") or "", ((b[0] + b[2]) // 2, (b[1] + b[3]) // 2), a.get("package", ""), a.get("resource-id", "")))
    return out


def press(match, what, seconds=25):
    def find(): return next((n for n in ui() if match(n)), None)
    n = until(find, what, seconds, 0.5)
    sh(f"input tap {n[1][0]} {n[1][1]}"); time.sleep(0.6)


def front(): return APP in sh("dumpsys activity activities | grep -m1 -E 'topResumedActivity|ResumedActivity'")
def key(k): sh(f"input keyevent {k}"); time.sleep(0.7)
def launch(): sh(f"am start -W -n {APP}/org.khana.reader.MainActivity"); until(front, "the window in front")
def status(): return page.js("return await jget('/api/read_status')")


TEXT = "\n\n".join(f"بند {n}. پیرمرد کنار جوی آب نشسته بود و به صدای باد گوش می‌داد. باران که بند آمد، بچه‌ها بیرون دویدند." for n in range(1, 40))


def start_reading():
    page.js("await setSetting('autoPlay',false);await setSetting('eachPage',false);await setSetting('readAhead','now');await setSetting('backStep',-1);"
            f"await openFile(new File([{json.dumps(TEXT)}],'آزمایش.txt',{{type:'text/plain'}}));for(let i=0;i<100&&!S.paras.length;i++)await new Promise(r=>setTimeout(r,50));readFrom(0);return 1")
    return until(lambda: (lambda s: s if s.get("phase") == "playing" and s.get("elapsed", 0) > 0.2 else None)(status()), "the voice", 120)


TESTS = []
def test(f): TESTS.append(f); return f


@test
def screens_upright():
    """the page's own tests, held upright"""
    return in_page()


@test
def screens_sideways():
    """the page's own tests, held sideways"""
    sh("settings put system accelerometer_rotation 0; settings put system user_rotation 1"); time.sleep(2)
    try:
        # (Android's own «Viewing full screen», said once on each phone, lies over the page and takes its focus)
        if "ImmersiveModeConfirmation" in sh("dumpsys window | grep mCurrentFocus"): press(lambda n: n[0].lower() == "got it", "Android's «Got it»"); time.sleep(1)
        assert page.js("return innerWidth>innerHeight"), "the page did not turn"
        return in_page(reading=False)
    finally:
        sh("settings put system user_rotation 0"); time.sleep(2)
        assert page.js("return innerWidth<innerHeight"), "the page did not turn back"


def in_page(reading=True):
    page.js((HERE / "screens.js").read_text(encoding="utf-8") + "\nif(!window.__watch){window.__watch=1;window.__errors=window.__errors||[];console.error=(...a)=>__errors.push('kept from the reader: '+a.map(x=>String(x&&x.message||x)).join(' '));addEventListener('error',e=>__errors.push(e.message));addEventListener('unhandledrejection',e=>__errors.push('unhandled: '+String(e.reason&&e.reason.message||e.reason)));}return 1")
    names = page.js("return runScreenTests({list:true})")
    bad = []
    for n in names:
        r = page.js(f"return (await runScreenTests({{exact:{json.dumps(n)},reading:{json.dumps(reading)}}}))[0]||null")
        if r is None: continue
        if not r["ok"]: bad.append(f"{n}: {r['detail']}"); page.shot(f"page-{len(bad)}-{'up' if reading else 'side'}")
    assert not bad, f"{len(bad)} of {len(names)} failed\n    " + "\n    ".join(bad)
    return f"{len(names)} tests"


@test
def reading_without_the_window():
    """reading goes on with the app away and the screen off, and the headphone's buttons steer it"""
    start_reading(); key("HOME")
    until(lambda: not front(), "the app away")
    a = status(); time.sleep(4); b = status()
    assert b["active"] and not b["paused"] and (b["page"], b["para"], b["start"], b["elapsed"]) != (a["page"], a["para"], a["start"], a["elapsed"]), f"stood still: {a} {b}"
    note = sh("dumpsys notification --noredact | grep -A60 'pkg=" + APP + "' | head -120")
    assert "کتاب‌خوان" in note and "آزمایش" not in note, "the notification: " + note[:200]
    key("POWER"); time.sleep(3); assert status()["active"] and not status()["paused"], "stopped with the screen off"
    key("WAKEUP"); sh("wm dismiss-keyguard")
    key("127"); until(lambda: status()["paused"], "paused by the headphone"); s = status(); assert s["pauseReason"], "no reason said"
    key("126"); until(lambda: not status()["paused"], "going on")
    p = status()["para"]; key("87"); until(lambda: status().get("para", -1) > p, "the next paragraph", 60)
    until(lambda: status().get("elapsed", 0) > 0.3, "it is heard", 60); time.sleep(3); key("88")
    until(lambda: status().get("phase") == "playing", "back", 60)
    key("86"); until(lambda: not status()["active"], "stopped")
    launch(); return f"stalls {b['stalls']}"


@test
def the_characters_of_a_story():
    """the characters of a story speak with their own voices with the screen off, the narrator between them with the chosen one; switched off, one voice reads it all"""
    # (the first lines are for the time the screen takes to go off)
    tale = ["روزی روزگاری پیرزنی بود که با پسرش در ده کوچکی زندگی می‌کرد. تابستان بود و هوا خیلی گرم شده بود.", "پیرزن گفت: پسرم، برو از چشمه آب بیاور.", "پسر گفت: چشم، ننه جان. حالا می‌روم.", "پسر کوزه را برداشت و راه افتاد.", "گرگ پرسید: «کجا می‌روی؟» و جلوتر آمد.", "صدای باد می‌آمد."]
    def heard(cast):
        page.js(f"await setSetting('autoPlay',false);await setSetting('castVoices',{json.dumps(cast)});await openFile(new File([{json.dumps((chr(10) * 2).join(tale))}],'قصه.txt',{{type:'text/plain'}}));"
                "for(let i=0;i<100&&!S.paras.length;i++)await new Promise(r=>setTimeout(r,50));readFrom(0);return 1")
        until(lambda: status().get("phase") == "playing", "the voice", 120); key("HOME"); key("POWER"); said = {}
        def over():
            s = status()
            if s.get("voice") and s.get("para", -1) >= 0 and s["phase"] == "playing" and not s.get("between"): said[tale[s["para"]][s["start"]:s["end"]].strip()] = s["voice"]
            return not s["active"]
        until(over, "the end of the story", 150, 0.1); key("WAKEUP"); sh("wm dismiss-keyguard"); launch(); return said
    narrator = page.js("return S.settings.voice")
    try:
        said = heard(True); of = lambda w: next((v for t, v in said.items() if w in t), None)
        assert [of(w) for w in ("پیرزن گفت", "پسر گفت", "راه افتاد", "صدای باد")] == [narrator] * 4, f"the narrator {narrator}: {said}"
        old, boy, wolf = of("چشمه آب"), of("حالا می"), of("کجا می")
        assert old and boy and wolf and narrator not in (old, boy, wolf) and old != boy != wolf, f"the characters: {said}"
        plain = heard(False); assert set(plain.values()) == {narrator} and not any(t == "پسر گفت:" for t in plain), f"switched off: {plain}"
    finally: page.js("await setSetting('castVoices',false);return 1")
    return ", ".join(f"{t[:14]}: {v}" for t, v in said.items())


# a scanned book, made in the page: each page is a picture of two lines
SCAN = """const n=%d,lines=['پیرمرد کنار جوی آب نشسته بود.','باران که بند آمد، بچه‌ها بیرون دویدند.'],ink='q 595 0 0 842 0 0 cm /P Do Q';await document.fonts.load('56px Vazirmatn',lines[0]);
    const objs=['<</Type/Catalog/Pages 2 0 R>>',`<</Type/Pages/Kids[${Array.from({length:n},(_,i)=>3+3*i+' 0 R').join(' ')}]/Count ${n}>>`];
    for(let i=0;i<n;i++){const c=document.createElement('canvas'),g=c.getContext('2d');c.width=1240;c.height=1754;g.fillStyle='#fff';g.fillRect(0,0,1240,1754);g.fillStyle='#000';g.font='56px Vazirmatn, sans-serif';g.direction='rtl';g.textAlign='right';
      lines.forEach((l,k)=>g.fillText(l,1120,300+120*k+30*(i%%5)));const b=new Uint8Array(await(await new Promise(ok=>c.toBlob(ok,'image/jpeg',0.9))).arrayBuffer()),hex=Array.from(b,x=>x.toString(16).padStart(2,'0')).join('')+'>';
      objs.push(`<</Type/Page/Parent 2 0 R/MediaBox[0 0 595 842]/Resources<</XObject<</P ${5+3*i} 0 R>>>>/Contents ${4+3*i} 0 R>>`,`<</Length ${ink.length}>>stream\\n${ink}\\nendstream`,
        `<</Type/XObject/Subtype/Image/Width 1240/Height 1754/ColorSpace/DeviceRGB/BitsPerComponent 8/Filter[/ASCIIHexDecode/DCTDecode]/Length ${hex.length}>>stream\\n${hex}\\nendstream`)}
    let out='%%PDF-1.4\\n';const at=objs.map((x,i)=>{const k=out.length;out+=`${i+1} 0 obj${x}endobj\\n`;return k}),end=out.length;
    out+=`xref\\n0 ${objs.length+1}\\n0000000000 65535 f \\n`+at.map(k=>String(k).padStart(10,'0')+' 00000 n \\n').join('')+`trailer<</Size ${objs.length+1}/Root 1 0 R>>\\nstartxref\\n${end}\\n%%%%EOF`;
    await openFile(new File([out],'اسکن.pdf',{type:'application/pdf'}));"""


@test
def a_scan_is_read_with_the_screen_off():
    """a scanned book is read on, page after page, with the app away and the screen off: its pages are drawn by the app's page, which nobody sees then"""
    page.js("await setSetting('autoPlay',false);await setSetting('eachPage',false);await setSetting('readAhead','now');" + SCAN % 12 + "for(let i=0;i<400&&!S.paras.length;i++)await new Promise(r=>setTimeout(r,50));readFrom(0);return 1")
    until(lambda: status().get("phase") == "playing", "the voice", 120); key("HOME"); until(lambda: not front(), "the app away"); key("POWER")
    s = until(lambda: (lambda x: x if x.get("page", 0) >= 8 or not x["active"] else None)(status()), "the eighth page", 150, 5); assert s["active"], f"it stopped: {s}"
    key("WAKEUP"); sh("wm dismiss-keyguard"); launch()
    read = page.js("const r=[];for(let n=1;n<=8;n++)r.push((await getParas(n)).join(' '));stopReading();return r")
    assert all("پیرمرد" in t and "باران" in t for t in read), f"pages without their text: {read}"
    return f"stalls {s['stalls']}, {s['stalled'] / 1000:.0f} s of waiting"


@test
def a_file_is_made_with_the_app_away():
    """while a sound file is made the page stays awake with the app away (it draws the pages of a scan), and sleeps when that is over"""
    page.js("await setSetting('autoPlay',false);await openFile(new File([Array(60).fill(" + json.dumps(TEXT) + ").join('\\n\\n')],'بلند.txt',{type:'text/plain'}));openSave('mp3');"
            "document.querySelector('input[name=scope][value=all]').checked=true;document.getElementById('mp3Start').click();return 1")
    until(lambda: page.js("return !!job&&job.status==='running'"), "the file begun", 30); key("HOME"); until(lambda: not front(), "the app away"); time.sleep(3)
    assert page.js("return document.hidden") is False, "the page sleeps while the file is made"
    page.js("document.getElementById('mp3Cancel').click();return 1"); until(lambda: page.js("return job.status!=='running'"), "the file stopped", 60)
    until(lambda: page.js("return document.hidden"), "the page asleep again", 20); launch()
    page.js("document.querySelectorAll('.panel').forEach(p=>p.hidden=true);return 1")


@test
def the_end_of_a_book():
    """the last words of a book are followed to their end, and then the reading ends at once and says so"""
    page.js("await setSetting('autoPlay',false);await openFile(new File(['باران بند آمد. پیرمرد کنار جوی آب نشسته بود و به صدای باد گوش می‌داد.'],'پایان.txt',{type:'text/plain'}));"
            "for(let i=0;i<100&&!S.paras.length;i++)await new Promise(r=>setTimeout(r,50));readFrom(0);return 1")
    last = until(lambda: (lambda s: s if s.get("para") == 0 and s.get("start", 0) > 0 and s["phase"] == "playing" else None)(status()), "its last sentence", 90, 0.1)
    until(lambda: (lambda s: s.get("para") == 0 and s.get("elapsed", 0) > last["duration"] - 1)(status()), "the end of its last sentence", 8, 0.1)
    until(lambda: status().get("para", 0) < 0, "its closing words", 8, 0.1); t = time.time()
    until(lambda: not status()["active"], "the end", 30, 0.1); t = time.time() - t; assert t < 5, f"{t:.0f} s after the closing words began"
    until(lambda: not page.js("return reader.active"), "the page knows", 5); return f"{t:.1f} s after the closing words began"


@test
def a_pause_in_the_last_words():
    """a pause in the closing words of a book holds them: they go on afterwards, and only then the reading ends"""
    page.js("await setSetting('autoPlay',false);await openFile(new File(['باران بند آمد.'],'پایان.txt',{type:'text/plain'}));"
            "for(let i=0;i<100&&!S.paras.length;i++)await new Promise(r=>setTimeout(r,50));readFrom(0);return 1")
    until(lambda: (lambda s: s if s.get("phase") == "playing" and s.get("elapsed", 0) > 0.2 else None)(status()), "the voice", 120, 0.1)
    time.sleep(0.6); page.js("await jpost('/api/read_pause',{paused:true});return 1"); time.sleep(5); s = status()
    assert s["active"] and s["paused"], "a pause in the last seconds ended the reading"
    page.js("await jpost('/api/read_pause',{paused:false});return 1"); t = time.time()
    until(lambda: (lambda x: x["active"] and not x["paused"])(status()), "it goes on", 5, 0.05)
    until(lambda: not status()["active"], "the end", 15, 0.1); return f"ended {time.time() - t:.1f} s after it went on"


@test
def reading_goes_on_after_a_stop():
    """play on the headphone continues the open book from where it stopped"""
    start_reading(); key("87"); until(lambda: status().get("para", 0) >= 1 and status().get("phase") == "playing", "the second paragraph", 60)
    key("86"); until(lambda: not status()["active"], "stopped"); key("126")
    s = until(lambda: (lambda x: x if x["active"] and x.get("phase") == "playing" else None)(status()), "it goes on", 90)
    assert s["para"] >= 1, f"from the start again: {s}"
    # (stopped shortly before the end of a sentence, when the next one is written already: it goes on with the one that was being said)
    was = until(lambda: (lambda x: x if x.get("phase") == "playing" and x.get("duration", 0) > 2.5 and 0.7 < x["duration"] - x["elapsed"] < 1.3 else None)(status()), "the end of a sentence", 90, 0.05)
    page.js("await jpost('/api/read_stop',{});return 1"); key("126")
    s = until(lambda: (lambda x: x if x["active"] and x.get("phase") == "playing" else None)(status()), "it goes on again", 90, 0.1)
    assert (s["page"], s["para"], s["start"]) == (was["page"], was["para"], was["start"]), f"stopped in {was['para']}/{was['start']}, went on in {s['para']}/{s['start']}"
    page.js("stopReading();return 1"); until(lambda: not status()["active"], "stopped")


@test
def a_phone_call():
    """a call pauses the reading and says why; after it the reading goes on by itself, but not one the reader has paused"""
    if not A.serial.startswith("emulator-"): return
    call, playing = lambda what: adb("emu", "gsm", what, "5551234"), lambda x: x if x["active"] and not x["paused"] and x.get("phase") == "playing" else None
    start_reading()
    try:
        call("call"); s = until(lambda: (lambda x: x if x["paused"] else None)(status()), "the pause at a call", 30); assert "تماس" in s["pauseReason"], s["pauseReason"]
        time.sleep(3); assert status()["paused"], "it reads into the call"
        call("cancel"); g = until(lambda: playing(status()), "it goes on after the call", 30, 0.1); at = [(x["page"], x["para"], x["start"]) for x in (s, g)]
        assert at[0] <= at[1] and g["para"] - s["para"] <= 1, f"paused in {at[0]}, went on in {at[1]}"
        page.js("await jpost('/api/read_pause',{paused:true});return 1"); until(lambda: status()["paused"], "paused by the reader")
        call("call"); time.sleep(4); call("cancel"); time.sleep(4); assert status()["paused"], "a call ended the reader's own pause"
    finally: call("cancel"); page.js("stopReading();return 1"); until(lambda: not status()["active"], "stopped")


@test
def the_sleep_timer():
    """the sleep timer pauses the reading by itself"""
    start_reading(); page.js("await jpost('/api/read_sleep',{seconds:4});return 1")
    s = until(lambda: (lambda x: x if x["paused"] else None)(status()), "the pause", 15); assert "خواب" in s["pauseReason"], s["pauseReason"]
    page.js("stopReading();return 1")


def shake(times=6):
    for _ in range(times): adb("emu", "sensor", "set", "acceleration", "0:30:0"); time.sleep(0.05); adb("emu", "sensor", "set", "acceleration", "0:9.8:0"); time.sleep(0.05)


@test
def a_shake_starts_the_sleep_timer_again():
    """while the sleep timer fades the voice out, a shake starts the same time again, with the app away; the motion sensor is listened to then, with the screen off too, and at no other time; one push does nothing, nor does a shake with the switch off"""
    if not A.serial.startswith("emulator-"): return
    left = lambda: status().get("sleepLeft", 0)
    # (who listens: the lines of the sensor service with a + for a beginning and a - for an end, the newest first)
    def listening(): r = re.findall(rf"([+-]) 0x\w+ pid=\d+ uid={uid} ", sh("dumpsys sensorservice")); return bool(r) and r[0] == "+"
    uid = re.search(r"uid:(\d+)", sh(f"pm list packages -U {APP}"))[1]
    start_reading(); key("HOME"); until(lambda: not front(), "the app away")
    try:
        for on in (False, True):
            page.js(f"await jpost('/api/settings',{{...S.settings,shakeSleep:{json.dumps(on)}}});S.settings.shakeSleep={json.dumps(on)};await jpost('/api/read_pause',{{paused:false}});await jpost('/api/read_sleep',{{seconds:29}});return 1")
            until(lambda: 0 < left() <= 19, "the fading", 15, 0.2)
            time.sleep(0.6); assert listening() == on, f"the motion sensor is {'not ' if on else ''}listened to"
            if on:
                adb("emu", "sensor", "set", "acceleration", "0:30:0"); time.sleep(0.8); adb("emu", "sensor", "set", "acceleration", "0:9.8:0"); assert left() <= 19, "one push starts the timer again"
            shake()
            if on: until(lambda: left() >= 22, "the time starts again after a shake", 4, 0.2); assert not status()["paused"], "it is paused"
            # (the emulator hands quick pushes on only while its screen is on)
            if on: assert not listening(), "it is listened to outside the fading"; key("POWER"); until(lambda: 0 < left() <= 18, "the fading again", 18, 0.2); time.sleep(0.6); assert listening(), "it is not listened to with the screen off"
            # (the reading paused and the screen off, Android may put the app to sleep: the phone is woken before the page is asked)
            if on: until(lambda: not listening(), "the end of the time", 30, 1); key("WAKEUP"); sh("wm dismiss-keyguard"); launch()
            s = until(lambda: (lambda x: x if x["paused"] else None)(status()), "the pause at the end of the time", 25); assert "خواب" in s["pauseReason"], s["pauseReason"]
            time.sleep(0.5); assert not listening(), "the motion sensor is still listened to"
    finally:
        adb("emu", "sensor", "set", "acceleration", "0:9.8:0"); key("WAKEUP"); sh("wm dismiss-keyguard"); launch()
        page.js("await setSetting('shakeSleep',false);await jpost('/api/read_sleep',{seconds:0});stopReading();return 1")


@test
def the_next_book_of_the_list():
    """the books of the listening list are read one after another with the app away and the screen off, a scan among them, whose page is drawn while nobody sees it; after the last it ends, and a stop between two is a stop"""
    page.js("await setSetting('autoPlay',false);await setSetting('eachPage',false);await setSetting('readAhead','now');S.settings.playlist=[];savePlaylist();await keepPlaylistCopies();"
            "const f=(n,t)=>new File([t],n+'.txt',{type:'text/plain'});"
            + (SCAN % 1).replace("await openFile(", "const scan=(").replace("اسکن", "میانه")
            + "for(const x of [f('اول','باران بند آمد.'),scan,f('دوم','پیرمرد کنار جوی آب نشسته بود.')])if(!await addToPlaylist(fileKey(x),x))throw new Error('not added');return 1")
    page.js("await readFromPlaylist(playlistItems()[0].k);return 1")
    until(lambda: status().get("phase") == "playing", "the first book", 90); key("HOME"); until(lambda: not front(), "the app away"); key("POWER")
    service = lambda: re.findall(r"ServiceRecord\{(\w+)[^}]*ReadService", sh(f"dumpsys activity services {APP}"))
    try:
        name, first = lambda: page.js("return S.doc?S.doc.name:''"), service()
        until(lambda: "میانه" in name(), "the scan is opened", 60, 0.5); until(lambda: status().get("phase") == "playing" and status().get("para", -1) >= 0, "the scan is read", 90)
        until(lambda: "دوم" in name(), "the third book is opened", 90, 0.5); until(lambda: status().get("phase") == "playing", "the third book is read", 60)
        # (Android lets no service be started with the app away: it has to be the same one from book to book)
        assert first and service() == first, f"the service was started anew: {first} {service()}"
        until(lambda: not status()["active"], "the end of the list", 90); assert "دوم" in name(), "something follows the last book"
        nothing_left()
    finally:
        key("WAKEUP"); sh("wm dismiss-keyguard"); launch()
    until(lambda: not page.js("return reader.active||!!playlist.going"), "the page knows", 10)
    page.js("for(const x of playlistItems())delete x.h;savePlaylist();stopReading();return 1")
    # stopped while the next book is awaited: nothing follows
    page.js("await readFromPlaylist(playlistItems()[0].k);return 1"); until(lambda: status().get("phase") == "playing", "the first book again", 90)
    page.js("window.__going=playlistGoesOn;playlistGoesOn=()=>true;return 1"); until(lambda: status().get("phase") == "next_book", "between two books", 60, 0.1)
    page.js("playlistGoesOn=window.__going;stopReading();return 1"); until(lambda: not status()["active"], "stopped between two books", 10); time.sleep(2); assert not status()["active"], "it reads on after a stop"; nothing_left()
    page.js("S.settings.playlist=[];savePlaylist();await keepPlaylistCopies();return 1")


@test
def each_sentence_again():
    """each sentence is said three times with a rest after it, with the screen off; switched off, once"""
    rests = 0
    def heard(seconds):
        nonlocal rests
        seen, end, last = [], time.time() + seconds, None
        while time.time() < end:
            s = status(); at = (s.get("para"), s.get("start"))
            if s.get("phase") != "playing": continue
            if s["rest"]: assert s["elapsed"] >= s["duration"], "words are marked in the rest"; rests += last is not None; last = None
            elif at != last: seen.append(at); last = at
            time.sleep(0.05)
        return seen
    times = lambda seen: [seen.count(a) for a in dict.fromkeys(seen)]
    try:
        page.js("await setSetting('repeatTimes',3);await setSetting('repeatPause',1);return 1"); start_reading(); key("HOME"); key("POWER"); on = times(heard(40)); rested = rests
        key("WAKEUP"); sh("wm dismiss-keyguard"); launch(); page.js("stopReading();await setSetting('repeatTimes',1);await setSetting('repeatPause',2);return 1"); start_reading(); off = times(heard(30))
    finally: key("WAKEUP"); sh("wm dismiss-keyguard"); launch(); page.js("stopReading();await setSetting('repeatTimes',1);await setSetting('repeatPause',2);return 1")
    # (the first saying may have begun before the counting, and the last is cut off by its end)
    assert len(on) >= 3 and set(on[1:-1]) == {3} and on[0] in (2, 3), f"said so many times: {on}"
    assert abs(rested - sum(on)) <= 1 and rests == rested, f"{rested} rests for {sum(on)} sayings, then {rests - rested} with it off"
    assert len(off) >= 2 and set(off) == {1}, f"switched off, said so many times: {off}"
    return f"{on}, then {off}"


@test
def characters_repeated():
    """a sentence said again is said by the same characters and the narrator as the first time, with the screen off"""
    # (the first lines are for the time the screen takes to go off)
    story = "روزی روزگاری بزی بود که با بچه‌هایش در خانه‌ی کوچکی زندگی می‌کرد.\n\nشنگول گفت: «من از گرگ نمی‌ترسم و در را باز نمی‌کنم.»\n\nمنگول گفت: «من هم نمی‌ترسم، برادر جان.»\n\nمادرشان به خانه برگشت و در را بست.\n\nباران تمام شب بارید."
    try:
        page.js("await setSetting('autoPlay',false);await setSetting('eachPage',false);await setSetting('castVoices',true);await setSetting('repeatTimes',2);await setSetting('repeatPause',1);"
                f"await openFile(new File([{json.dumps(story)}],'قصه.txt',{{type:'text/plain'}}));for(let i=0;i<100&&!S.paras.length;i++)await new Promise(r=>setTimeout(r,50));return 1")
        plan = page.js("await findCast(S.page,S.paras);return piecesFor(S.page,S.paras,0).map(q=>[q.p,q.near.voice||S.settings.voice])"); narrator = page.js("return S.settings.voice")
        page.js("readFrom(0);return 1"); until(lambda: status().get("phase") == "playing", "the voice", 120); key("HOME"); key("POWER")
        heard, end = [], time.time() + 100
        while time.time() < end:
            s = status()
            if s.get("phase") == "playing" and not s["rest"] and s.get("para", -1) >= 0:
                x = [s["para"], s["voice"]]
                if not heard or heard[-1] != x: heard.append(x)
            if s.get("para") == 4: break
            time.sleep(0.05)
    finally: key("WAKEUP"); sh("wm dismiss-keyguard"); launch(); page.js("stopReading();await setSetting('castVoices',false);await setSetting('repeatTimes',1);await setSetting('repeatPause',2);return 1")
    want = [x for k, x in enumerate(plan) if 0 < x[0] < 4 and plan[k - 1] != x]; said = [x for x in heard if 0 < x[0] < 4]
    speakers = {v for p, v in want if v != narrator}; assert len(speakers) == 2, f"the page finds other speakers: {want}"
    assert said == want, f"heard {said}, not {want}"
    return f"{len(speakers)} characters and the narrator"


@test
def back():
    """Back shuts a window of the page first, and then leaves the app without ending it"""
    page.js("closeCurrentDoc(true);openPanel('helpPanel');return 1"); key("BACK")
    assert page.js("return document.getElementById('helpPanel').hidden") and front(), "Back did not shut the window"
    # (the panel over the reading bar is no window, but shuts first too)
    assert page.js("await setSetting('autoPlay',false);await openFile(new File([" + json.dumps(TEXT) + "],'برگشت.txt',{type:'text/plain'}));for(let i=0;i<100&&!S.paras.length;i++)await new Promise(r=>setTimeout(r,50));return S.paras.length"), "no book"
    for button in ("quickPage", "dockMore"):
        page.js(f"document.getElementById('{button}').click();return 1"); assert not page.js("return document.getElementById('dockPanel').hidden"), f"{button} does not open"
        key("BACK"); assert front() and page.js("return document.getElementById('dockPanel').hidden"), f"Back did not shut what {button} opened"
    page.js("closeCurrentDoc(true);return 1")
    pid = sh(f"pidof {APP}"); key("BACK"); until(lambda: not front(), "the app goes away"); assert sh(f"pidof {APP}") == pid, "the app ended"
    launch()


# start, stop, start, stop, a few milliseconds apart, many times over: a stop can land while the service is still setting itself
# up, or while the one before it is still going away, and Android ends the whole app if a service is stopped in that state
def hammer(start, stop, others, times=120):
    return (f"const wait=ms=>new Promise(r=>setTimeout(r,ms)),start=()=>{start},stop=()=>{stop},others=[{','.join('()=>' + o for o in others)}];"
            f"for(let i=0;i<{times};i++){{const a=start();await wait(i%24);"
            "const o=others.filter((f,k)=>(i+k)%3==0).map((f,k)=>wait((i*7+k*5)%19).then(f).catch(()=>0));"
            "const b=stop();await wait(i%5);const c=start();await wait(i%11);await Promise.all([a,b,c,...o,stop()]);}"
            "await wait(1500);await stop();await wait(1500);return 1")


def nothing_left():
    """After a stop: no service of the app goes on, nothing of it keeps the phone awake, and its notification is gone."""
    until(lambda: not re.search(r"ServiceRecord\{[^}]*/org\.khana\.reader\.(Read|AudioFile)Service", sh(f"dumpsys activity services {APP}")), "the end of the service", 10)
    until(lambda: not re.search(r"WAKE_LOCK\s+'khana:(reading|audio)", sh("dumpsys power")), "the end of the wake lock", 10)
    until(lambda: not re.search(rf"NotificationRecord\([^\n]*pkg={re.escape(APP)}[^\n]* id=[23] ", sh("dumpsys notification --noredact")), "the end of the notification", 10)


# (a reading of the open book from its first line, as the page asks for it)
ASK = ("window.__req={doc:S.doc.id,pages:S.doc.pages,page:S.page,para:0,start:0,isTyped:!!S.doc.isTyped,voice:S.settings.voice,speed:1,sentencePause:'normal',smoothBuffer:'normal',"
       "readAhead:'now',eachPage:false,tr:false,rev:false,yeh:false,autoNext:true,announceEnd:false,announceTitle:false,exact:false,reason:''};return 1")


@test
def stopped_as_it_starts():
    """reading started and stopped over and over, milliseconds apart, the other buttons in between: the app stays, and nothing reads on"""
    page.js("await setSetting('autoPlay',false);await openFile(new File([" + json.dumps(TEXT) + "],'آزمایش ۲.txt',{type:'text/plain'}));for(let i=0;i<100&&!S.paras.length;i++)await new Promise(r=>setTimeout(r,50));return 1")
    pid = sh(f"pidof {APP}")
    page.js(ASK)
    page.js(hammer("jpost('/api/read_start',window.__req)", "jpost('/api/read_stop',{})", [
        "jpost('/api/read_pause',{paused:true})", "jpost('/api/read_pause',{paused:false})", "jpost('/api/read_skip',{dir:1,by:'sentence'})",
        "jpost('/api/read_skip',{dir:-1,by:'step'})", "jpost('/api/read_volume',{volume:0.7})", "jget('/api/read_status')"]))
    assert sh(f"pidof {APP}") == pid, "the app ended"
    assert not status()["active"], "it reads on"
    nothing_left()


@test
def between_two_sentences():
    """asked between two sentences, when one reading has ended and the next has not begun, the page goes on; a reading that did end, ends"""
    start_reading()
    r = page.js("""const real=window.fetch,wait=ms=>new Promise(r=>setTimeout(r,ms));
        const say=async(n,more)=>{let k=n;const none=JSON.stringify({active:false,error:'',stopReason:'',sleepLeft:0,sleepUntilPage:0,...more});
          window.fetch=(u,o)=>String(u&&u.url||u).includes('/api/read_status')&&k>0?(k--,Promise.resolve(new Response(none,{headers:{'Content-Type':'application/json'}}))):real.call(window,u,o);
          for(let i=0;i<100&&k>0&&reader.active;i++)await wait(50);await wait(600);window.fetch=real;if(k===n)throw new Error('the page never asked');return reader.active};
        try{if(!await say(1,{}))return 'one empty answer stopped it';
            if(!await say(6,{changing:true}))return 'it did not wait for the next sentence';
            for(let k=0;k<20;k++){window.skipSentence(1);await wait(130+k*11);if(!reader.active)return 'it stopped by itself after '+(k+1)}
            await jpost('/api/read_stop',{});await wait(1500);return reader.active?'a reading that ended seems to go on':''}
        finally{window.fetch=real;stopReading()}""")
    assert not r, r


@test
def in_the_pause_after_a_sentence():
    """in the pause after a sentence «again» and «back» say that one, and «next» the one to come"""
    order = lambda s: (s["page"], s["para"], s["start"])
    page.js("await setSetting('sentencePause','xlong');return 1")
    try:
        for way, name in ((0, "again"), (-1, "back"), (1, "next")):
            start_reading(); heard = status(); end = time.time() + 90
            while True:
                s = status(); assert time.time() < end, "no pause between two sentences"
                if s.get("between") and s["phase"] == "playing" and order(s) > order(heard): break
                if s.get("active") and not s.get("between"): heard = s
                time.sleep(0.03)
            old = s["session"]; page.js(f"skipSentence({way});return 1")
            to = until(lambda: (lambda x: x if x.get("active") and x.get("session") != old and x.get("phase") == "playing" else None)(status()), "the jump", 60, 0.1)
            assert order(to) == (order(s) if way > 0 else order(heard)), f"«{name}» after {order(heard)}, before {order(s)}, went to {order(to)}"
            page.js("stopReading();return 1"); until(lambda: not status()["active"], "stopped")
    finally: page.js("await setSetting('sentencePause','normal');return 1")


@test
def open_with():
    """a file from another app: refused while the switch is off, opened when it is on"""
    (TMP / "from another app.txt").write_text("این متن از یک برنامه‌ی دیگر آمده است.", encoding="utf-8")
    adb("push", str(TMP / "from another app.txt"), "/sdcard/Download/khana-test.txt", check=True)
    sh("content call --uri content://media/ --method scan_file --arg /sdcard/Download/khana-test.txt")
    row = until(lambda: re.search(r"_id=(\d+)", sh("content query --uri content://media/external/file --projection _id --where \"_display_name='khana-test.txt'\"")), "the file's address")
    send = lambda kind: sh(f"am start -W --grant-read-uri-permission -a android.intent.action.{kind} -t text/plain "
                           + (f"-d content://media/external/file/{row[1]}" if kind == "VIEW" else f"--eu android.intent.extra.STREAM content://media/external/file/{row[1]}") + f" -n {APP}/org.khana.reader.OpenWith")
    page.js("closeCurrentDoc(true);await jpost('/api/open_with',{on:false});return 1")
    r = send("VIEW"); assert "Error" in r or "does not exist" in r, "opened with the switch off: " + r
    assert page.js("return (await jpost('/api/open_with',{on:true})).on") is True, "the switch"
    done = []
    for kind in ("VIEW", "SEND"):
        page.js("closeCurrentDoc(true);return 1"); send(kind)
        until(lambda: page.js("return !!(S.doc&&S.paras.join().includes('برنامه‌ی دیگر'))"), kind, 20); done.append(kind)
    page.js("closeCurrentDoc(true);await jpost('/api/open_with',{on:false});return 1"); launch()


@test
def choose_a_file():
    """«باز کردن» shows the phone's own file list, and the file chosen opens"""
    page.js("closeCurrentDoc(true);return 1"); r = page.js("const b=document.getElementById('welcomeOpen');b.scrollIntoView({block:'center'});await new Promise(r=>setTimeout(r,300));const q=b.getBoundingClientRect();return [(q.left+q.width/2)*devicePixelRatio,(q.top+q.height/2)*devicePixelRatio]")
    y = int((re.search(r"statusBars[^\n]*?frame=\[0,0\]\[\d+,(\d+)\]", sh("dumpsys window")) or [0, 0])[1])
    sh(f"input tap {int(r[0])} {int(r[1]) + y}")
    until(lambda: any("documentsui" in n[2] for n in ui()), "the file list", 20)
    if not any("khana-test" in n[0] for n in ui()):
        press(lambda n: n[0] in ("Show roots", "نمایش ریشه‌ها"), "the list of places"); press(lambda n: n[0] in ("Downloads", "بارگیری‌ها"), "Downloads")
    # (its name; the picture above it has «Preview the file …», which opens another app)
    press(lambda n: n[0] == "khana-test.txt", "the file")
    until(lambda: page.js("return !!(S.doc&&S.paras.join().includes('برنامه‌ی دیگر'))"), "the file open", 20)


def save_as(name):
    until(lambda: any("documentsui" in n[2] for n in ui()), "the «save as» screen", 180, 1)
    press(lambda n: n[0].upper() == "SAVE" or n[0] == "ذخیره", "its button")
    until(front, "the app again")
    have = until(lambda: [f for f in sh("ls -t /sdcard/Download /sdcard/Documents 2>/dev/null").splitlines() if f.endswith(name)], f"a file {name}", 20)
    where = next(d for d in ("Download", "Documents") if have[0] in sh(f"ls /sdcard/{d}"))
    until(lambda: int(sh(f"stat -c %s '/sdcard/{where}/{have[0]}'") or 0) > 200, "the file filled", 30)
    time.sleep(1); out = TMP / ("saved" + name); adb("pull", f"/sdcard/{where}/{have[0]}", str(out), check=True); sh(f"rm '/sdcard/{where}/{have[0]}'")
    return out


@test
def save_an_epub():
    """an EPUB goes where the reader chooses"""
    page.js("await openFile(new File(['سلام.\\n\\nاین یک کتاب کوتاه است.'],'کوتاه.txt',{type:'text/plain'}));openSave('epub');document.getElementById('mp3Start').click();return 1")
    z = zipfile.ZipFile(save_as(".epub")); assert z.read("mimetype") == b"application/epub+zip" and any("کتاب کوتاه" in z.read(n).decode("utf-8", "ignore") for n in z.namelist()), "not the text"
    page.js("document.querySelectorAll('.panel').forEach(p=>p.hidden=true);return 1")


@test
def save_a_translated_pdf():
    """a translated page becomes a PDF, set by the phone"""
    if not page.js("await openFile(new File(['The old teacher walked to the village every morning. He carried a lamp for the children.\\n\\nThe road was long and the winter was cold.'],'en.txt',{type:'text/plain'}));return S.doc.canTranslate"): return "a build without the translator"
    page.js("openSave('pdf');document.getElementById('mp3Start').click();return 1")
    d = save_as(".pdf").read_bytes(); assert d.startswith(b"%PDF") and b"%%EOF" in d[-20:] and len(d) > 5000, f"{len(d)} bytes"
    if A.shots: os.makedirs(A.shots, exist_ok=True); pathlib.Path(A.shots, "translated.pdf").write_bytes(d)
    page.js("document.querySelectorAll('.panel').forEach(p=>p.hidden=true);await setSetting('translate',false);return 1"); return f"{len(d)} bytes"


@test
def the_sound_file():
    """a sound file made in the app plays, at another speed, pauses, moves and stops"""
    page.js("await openFile(new File(['سلام. امروز هوا خوب است و باد آرامی می‌وزد. بچه‌ها در کوچه بازی می‌کنند.'],'صدا.txt',{type:'text/plain'}));openSave('mp3');document.getElementById('mp3Start').click();return 1")
    n = until(lambda: page.js("const j=await jget('/api/library');const f=(j.files||[])[0];return job&&job.status!=='running'&&f?f.name:null"), "the file", 180, 1)
    st = lambda: page.js("return await jget('/api/lib_play_status')")
    page.js(f"document.querySelectorAll('.panel').forEach(p=>p.hidden=true);await jpost('/api/lib_play_start',{{name:{json.dumps(n)},speed:0.5}});return 1")
    a = until(lambda: (lambda s: s if s.get("positionMs", 0) > 0 else None)(st()), "it plays"); assert a["name"] == n and a["durationMs"] > 1500, str(a)
    page.js("await jpost('/api/lib_play_pause',{paused:true});return 1"); until(lambda: st().get("paused"), "paused")
    page.js("await jpost('/api/lib_play_seek',{positionMs:1000});return 1"); until(lambda: 850 <= st().get("positionMs", 0) <= 1200, "moved")
    page.js("await jpost('/api/lib_play_speed',{speed:1.5});await jpost('/api/lib_play_pause',{paused:false});return 1"); until(lambda: st().get("positionMs", 0) > 1300 or not st()["active"], "goes on")
    page.js("await jpost('/api/lib_play_stop',{});return 1"); until(lambda: not st()["active"], "stopped")
    # (and started and stopped over and over: the app stays, and nothing plays on)
    pid = sh(f"pidof {APP}")
    page.js(ASK)
    page.js(hammer(f"jpost('/api/lib_play_start',{{name:{json.dumps(n)},speed:1}})", "Promise.all([jpost('/api/lib_play_stop',{}),jpost('/api/read_stop',{})])", [
        "jpost('/api/lib_play_pause',{paused:true})", "jpost('/api/lib_play_pause',{paused:false})", "jpost('/api/lib_play_seek',{positionMs:500})",
        "jpost('/api/lib_play_speed',{speed:2})", "jpost('/api/read_start',window.__req)", "jget('/api/lib_play_status')"]))
    assert sh(f"pidof {APP}") == pid, "the app ended"
    assert not st()["active"] and not status()["active"], "it plays on"
    nothing_left()
    page.js(f"await jpost('/api/library_delete?name='+encodeURIComponent({json.dumps(n)}),{{}});return 1"); return f"{a['durationMs']} ms"


@test
def a_voice_sample():
    """a voice sample that is not WAV is decoded by the phone"""
    wav = next(iter(sorted((ROOT / "voices").glob("*.wav"))), None)
    if not wav or not os.path.exists("/usr/bin/afconvert"): return "no sample here"
    subprocess.run(["/usr/bin/afconvert", "-f", "m4af", "-d", "aac", str(wav), str(TMP / "v.m4a")], check=True)
    b = base64.b64encode((TMP / "v.m4a").read_bytes()).decode()
    r = page.js(f"const b=Uint8Array.from(atob('{b}'),c=>c.charCodeAt(0));const send=async(d,n)=>{{try{{const r=await api('/api/myvoice?name='+n,{{method:'POST',body:d.buffer}});return [r.status,await r.text()]}}catch(e){{return [0,e.message]}}}};return [await send(b,'v.m4a'),await send(new Uint8Array(4000),'v.mp3')]")
    assert r[0][0] == 200 and "error" not in r[0][1], f"the sample: {r[0]}"
    assert "باز نشد" in r[1][1], f"a broken file: {r[1]}"
    page.js("await jpost('/api/myvoice_delete',{}).catch(()=>0);return 1"); return r[0][1][:80]


@test
def lock_on_leaving():
    """the lock set to «at once» shuts when the app is left, and the reading stops"""
    page.js("await jpost('/api/lock_set',{password:'test-only-123'});await jpost('/api/lock_timeout',{timeout:0});return 1")
    try:
        start_reading(); key("HOME"); until(lambda: page.js("return (await jget('/api/lock_status')).locked"), "locked", 15); launch()
        until(lambda: page.js("return document.body.classList.contains('locked')"), "the lock screen", 10)
        assert page.js("const r=await fetch('/api/read_status',{headers:{'X-Khana-Token':TOKEN}});return r.status") == 423, "the reading still answers"
    finally:
        page.js("document.getElementById('lockPw').value='test-only-123';document.getElementById('lockGo').click();return 1")
        until(lambda: not page.js("return document.body.classList.contains('locked')"), "unlocked", 40)
        page.js("await jpost('/api/lock_off',{password:'test-only-123'});return 1")
    assert not status()["active"], "still reading"


@test
def many_requests_at_once():
    """forty requests at the same moment all arrive, and a book opened among them opens"""
    lost = page.js("const all=[...Array(40)].map((_,i)=>api('/api/shellbar',{method:'POST',body:'#ffffff #0000'+(10+i)}));"
                   "const file=openFile(new File(['سلام. این یک کتاب است.'],'میان درخواست‌ها.txt',{type:'text/plain'}));"
                   "const r=await Promise.allSettled(all);await file;"
                   "return r.filter(x=>x.status==='rejected').map(x=>String(x.reason&&x.reason.message))")
    opened = page.js("const ok=!!(S.doc&&S.paras.length);if(S.doc)closeCurrentDoc(true);return ok")
    assert not lost and opened, f"{len(lost)} of 40 lost ({lost[:1]}), the book opened: {opened}"


@test
def small_answers():
    """what the shell itself answers: the bar's colours, the battery, the clipboard, strangers"""
    r = page.js("""const st=async(p,o={})=>(await fetch(p,o)).status, T={'X-Khana-Token':TOKEN};
      return {bar:(await jpost('/api/shellbar','x').catch(e=>'refused')), battery:(await jget('/api/battery_opt')).ignoring, clip:(await api('/api/clip',{method:'POST',body:new TextEncoder().encode('متن').buffer})).status,
        stranger:await st('/api/read_status'), wrong:await st('/api/battery_opt',{headers:{'X-Khana-Token':'x'}}), pdfjs:await st('/pdfjs/frame.html').catch(()=>0), far:await fetch('https://example.org/').then(r=>r.status).catch(()=>'no'), none:await st('/api/read_nothing',{method:'POST',headers:T})}""")
    assert isinstance(r["battery"], bool) and r["clip"] == 200 and r["stranger"] == 403 and r["wrong"] == 403 and r["pdfjs"] == 403 and r["far"] == "no" and r["none"] == 400, str(r)
    assert "FLAG_SECURE" in sh(f"dumpsys window windows | grep -A40 '{APP}/org.khana.reader.MainActivity' | grep -m1 -o 'SECURE'") or "SECURE" in sh(f"dumpsys window windows | grep -A40 '{APP}/org.khana.reader.MainActivity'"), "the window can be photographed"


@test
def the_page_dies():
    """the page's process ends (as when memory runs out): the page comes back"""
    try: page.k.settimeout(5); page.call("Page.crash")
    except Exception: pass
    time.sleep(2); page.open(40); until(lambda: page.js("return typeof S==='object'&&!!S.settings&&!document.getElementById('welcome').hidden"), "the first page", 30)


@test
def closing_the_app():
    """swiped away while it reads: the reading ends and the process with it; the next start is quick"""
    start_reading(); t = re.search(r"\* Task\{\S+ #(\d+)[^\n]*" + re.escape(APP), sh("dumpsys activity activities")); assert t, "no task"
    sh(f"am stack remove {t[1]}"); until(lambda: not sh(f"pidof {APP}"), "the process ends", 15)
    a = time.time(); launch(); page.open(60); until(lambda: page.js("return typeof S==='object'&&!!S.settings"), "the page", 30); assert not status()["active"], "it reads again"
    return f"{time.time() - a:.1f} s"


def started(): launch(); page.open(600); until(lambda: page.js("return typeof S==='object'&&!!S.settings"), "the start", 300, 1)


def update(locked):
    """What a reader has in the app is made with the older version; the newer one is put over it; then everything is looked for."""
    adb("uninstall", APP); adb("install", A.update_from, check=True, timeout=900)
    sh("svc power stayon true; input keyevent WAKEUP; wm dismiss-keyguard"); started(); version = lambda: re.search(r"versionName=(\S+)", sh(f"dumpsys package {APP}"))[1]
    old = version()
    if locked: page.js("await jpost('/api/lock_set',{password:'test-only-123'});return 1")   # (first: setting it takes away the copies of recent books)
    page.js("""S.settings.recentCopies=true;S.settings.fontSize=37;S.settings.speed=1.25;S.settings.lineHeight=2.6;S.settings=await jpost('/api/settings',S.settings);await jpost('/api/open_with',{on:true});
      await openFile(new File(['سلام. کنار دیوار نشستم.\\n\\nباد از سمت کرمان می‌آمد.'],'به‌روزرسانی.txt',{type:'text/plain'}));for(let i=0;i<100&&!S.paras.length;i++)await new Promise(r=>setTimeout(r,50));
      await sendEdit({kind:'word',from:'دیوار',to:'پنجره'});await saveLexicon({...(S.settings.lexicon||{}),'کرمان':'کِرمان'});await markHereNow();return 1""")
    until(lambda: page.js("return marks.list.length===1"), "the bookmark"); page.js("marks.list[0].note='یادداشت من';await saveMarks();openSave('mp3');document.getElementById('mp3Start').click();return 1")
    until(lambda: page.js("const j=await jget('/api/library');return job&&job.status!=='running'&&(j.files||[]).length===1"), "the sound file", 180, 1)
    look = """const s=S.settings,l=await jget('/api/library');return {size:s.fontSize,speed:s.speed,line:s.lineHeight,said:s.lexicon['کرمان'],recent:recentList().map(r=>r.name),copies:(await jget('/api/recent')).keys.length,
      sound:(l.files||[]).map(f=>[f.name,f.size]),openWith:(await jget('/api/open_with')).on,book:S.paras.join(' | '),marks:marks.list.map(m=>[m.page,m.para,m.note])}"""
    time.sleep(1); before = page.js(look)
    assert before["size"] == 37 and before["said"] and before["copies"] == 1 and len(before["sound"]) == 1 and before["openWith"] is True and "پنجره" in before["book"] and before["marks"][0][2] == "یادداشت من", f"not made: {before}"
    adb("install", "-r", A.apk, check=True, timeout=900); started()
    if locked:
        until(lambda: page.js("return document.body.classList.contains('locked')"), "the lock screen", 10)
        page.js("document.getElementById('lockPw').value='test-only-123';document.getElementById('lockGo').click();return 1"); until(lambda: not page.js("return document.body.classList.contains('locked')"), "unlocked", 40)
    until(lambda: page.js("return !!document.querySelector('#continueCard:not([hidden]) #continueOpen')"), "the recent book on the first page"); page.js("document.getElementById('continueOpen').click();return 1")
    until(lambda: page.js("return S.paras.length>0"), "the book", 20); page.js("await loadMarks();return 1"); after = page.js(look)
    assert after == before, "not the same:\n  " + "\n  ".join(f"{k}: {before[k]} -> {after[k]}" for k in before if before[k] != after[k])
    if locked: page.js("await jpost('/api/lock_off',{password:'test-only-123'});return 1")
    return f"{old} -> {version()}"


def main():
    if A.update_from:
        assert A.apk, "--update-from needs --apk"; bad = 0
        for locked in (False, True):
            try: print(f"ok   an update keeps what the reader has{', locked with a password' if locked else ''}: {update(locked)}", flush=True)
            except Exception as e: bad += 1; print(f"FAIL an update{', locked' if locked else ''}: {type(e).__name__}: {e}", flush=True)
        return 1 if bad else 0
    # (an open app replaced and emptied at once: Android then shows its window without starting it)
    if A.apk: print("installing…", flush=True); sh(f"am force-stop {APP}"); adb("install", "-r", A.apk, check=True, timeout=900); sh(f"pm clear {APP}")
    adb("logcat", "-b", "crash", "-c"); sh(f"pm grant {APP} android.permission.POST_NOTIFICATIONS; svc power stayon true; input keyevent WAKEUP; wm dismiss-keyguard")
    sh("settings put global hide_error_dialogs 1") # (a crashed app ends at once: the phone's own window would hold it for five minutes)
    t = time.time(); started(); print(f"started in {time.time() - t:.0f} s", flush=True)
    good = bad = 0
    for f in TESTS:
        if A.only and not any(o in f.__name__ for o in A.only.split(",")): continue
        t = time.time()
        try: d = f() or ""; ok = True
        except Exception as e:
            ok, d = False, f"{type(e).__name__}: {e}"
            try: page.shot(f.__name__)
            except Exception: pass
            # (the next test starts from the app in front, with its page)
            try:
                key("WAKEUP")
                if not front(): launch()
                page.open(30); page.js("stopReading();document.querySelectorAll('.panel').forEach(p=>p.hidden=true);return 1")
            except Exception as e: d += f" (and then: {e})"
        good, bad = good + ok, bad + (not ok)
        print(f"{'ok  ' if ok else 'FAIL'} {f.__doc__} ({time.time() - t:.0f} s){': ' + d if d else ''}", flush=True)
    crash = sh(f"logcat -b crash -d | grep -E 'FATAL|{APP}|Exception' | head -20")
    if APP in crash: bad += 1; print("FAIL the phone's crash log:\n" + crash)
    print(f"{good} passed, {bad} failed"); return 1 if bad or not good else 0


sys.exit(main())
