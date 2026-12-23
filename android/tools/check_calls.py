#!/usr/bin/env python3
"""Every system call in the app's program must exist on the oldest Android it says it runs on.

  python3 -I check_calls.py DEXDUMP api-versions.xml classes.dex MIN_API

The compiler sees only the newest Android, so a call that older phones lack compiles, works on a new phone and ends the app on an old
one (until 1.96: Files.readString at each start after the first, URLEncoder with a Charset at each reading). Calls newer than MIN_API are listed
below, each looked at once: it stands behind a check of Build.VERSION.SDK_INT in the source. Any other stops the build."""
import re, subprocess, sys, xml.etree.ElementTree as E

GUARDED = {
    "android/app/Activity.getMainExecutor", "android/content/ClipboardManager.clearPrimaryClip", "android/content/pm/PackageInfo.getLongVersionCode",
    "android/app/Service.startForeground", "android/media/AudioAttributes$Builder.setAllowedCapturePolicy",
    "android/os/PowerManager.addThermalStatusListener", "android/os/PowerManager.getCurrentThermalStatus",
    "android/view/Window.getInsetsController", "android/view/WindowInsets.getInsets",
    "android/view/WindowInsets$Type.displayCutout", "android/view/WindowInsets$Type.ime", "android/view/WindowInsets$Type.systemBars",
    "android/view/WindowInsetsController.hide", "android/view/WindowInsetsController.show",
    "android/view/WindowInsetsController.setSystemBarsAppearance", "android/view/WindowInsetsController.setSystemBarsBehavior",
    "android/webkit/WebView.setImportantForContentCapture", "android/media/AudioTrack.setStartThresholdInFrames",
    "android/app/Activity.getOnBackInvokedDispatcher", "android/window/OnBackInvokedDispatcher.registerOnBackInvokedCallback",
    "android/content/Intent.getParcelableExtra", "android/webkit/WebSettings.setAlgorithmicDarkeningAllowed",
    "android/widget/LinearLayout.setAccessibilityDataSensitive",
}
dexdump, versions, dex, oldest = sys.argv[1], sys.argv[2], sys.argv[3], int(sys.argv[4])
number = lambda s: int(s.split(".")[0])
known = {}
for c in E.parse(versions).getroot().findall("class"):
    first = number(c.get("since", "1"))
    known[c.get("name")] = (first, {m.get("name"): number(m.get("since", str(first))) for m in c if m.tag == "method"},
                            [x.get("name") for x in c if x.tag in ("extends", "implements")])


def since(cls, method):
    """The first Android with this method (its own or an ancestor's), None: not the system's."""
    if cls not in known: return None
    first, methods, above = known[cls]
    if method in methods: return max(first, methods[method])
    found = [n for n in (since(a, method) for a in above) if n]
    return max(first, min(found)) if found else None


calls, bad = 0, set()
for line in subprocess.run([dexdump, "-d", dex], capture_output=True, text=True, check=True).stdout.splitlines():
    m = re.search(r"invoke-\S+ .*?, L([^;]+);\.([^:]+):(\([^ ]*)", line)
    if not m: continue
    calls += 1
    n = since(m[1], m[2] + m[3])
    if n and n > oldest and f"{m[1]}.{m[2]}" not in GUARDED: bad.add(f"Android API {n}: {m[1].replace('/', '.')}.{m[2]}{m[3]}")
if not calls: sys.exit("no calls found: is this a program?")
if bad: sys.exit("THESE CALLS DO NOT EXIST ON THE OLDEST ANDROID (API %d):\n  %s" % (oldest, "\n  ".join(sorted(bad))))
print(f"{calls} calls, none missing on Android API {oldest}")
