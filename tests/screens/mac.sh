#!/bin/bash
# The screen tests on this Mac: the real page, the real core, at three sizes at the same time (a window, a phone, a phone held sideways).
# The first one draws PDFs as the Mac app does, in a web view of their own; the others in a frame of the page, as on Windows and Android.
# The last one has scroll bars that always show, as on a Mac with a mouse (and as on GitHub): they take room from the page.
#   tests/screens/mac.sh [only]     (a part of a test's name)
# KHANA_TEST_SHOTS=folder: a picture of each screen that failed. KHANA_TEST_LOG=file: every test's line, with its time.
# Needs target/release/khana-cli (cargo build --release), the models and the libraries. Uses empty folders of its own, no real data.
set -uo pipefail
cd "$(dirname "$0")/../.."
# (not a name beginning «khana-»: the app clears such temporary files when it starts, and another test's folder with them)
W=$(mktemp -d "${TMPDIR:-/tmp}/ketab-screens.XXXXXX"); pids=()
trap 'kill ${pids[@]+"${pids[@]}"} 2>/dev/null; wait 2>/dev/null; rm -rf "$W"' EXIT
[ -z "${KHANA_TEST_SHOTS:-}" ] || mkdir -p "$KHANA_TEST_SHOTS" || exit 2
swiftc -O tests/screens/run.swift -o "$W/run" || exit 2
export DYLD_LIBRARY_PATH="$PWD/vendor/lib" KHANA_MODELS="${KHANA_MODELS:-$PWD/models}"
runs=()
port=${KHANA_TEST_PORT:-18765}
for size in "1100 800" "390 844" "844 390"; do
  read -r w h <<< "$size"
  mkdir -p "$W/$w/Downloads"
  bars=(); [ "$w" = 844 ] && bars=(-AppleShowScrollBars Always)
  HOME="$W/$w" KHANA_LIBRARY_DIR="$W/$w/Downloads" ./target/release/khana-cli serve $port 2> "$W/$w.serve" & pids+=($!)
  (for _ in $(seq 100); do curl -s -o /dev/null "http://127.0.0.1:$port/" && break; sleep 0.1; done
   KHANA_TEST_PDF_VIEW=$((w > 1000)) "$W/run" "http://127.0.0.1:$port/" tests/screens/screens.js "$w" "$h" "${1:-}" ${bars[@]+"${bars[@]}"}) > "$W/$w.out" 2>&1 & runs+=($!)
  port=$((port + 1))
done
bad=0
for r in "${runs[@]}"; do wait "$r" || bad=1; done
for w in 1100 390 844; do echo "== $w wide"; grep -v '^ok ' "$W/$w.out"; done
[ -n "${KHANA_TEST_LOG:-}" ] && cat "$W"/*.out > "$KHANA_TEST_LOG"
exit $bad
