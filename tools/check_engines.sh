#!/bin/bash
# check_engines.sh FILE... : stops the build if an engine library can report to its maker or reach a network.
# Microsoft's own builds of ONNX Runtime carry usage reporting (its "1DS" telemetry, switched on by default): the Android
# ones from 1.29 on, the Mac ones at least from 1.32 on. Only a build without that code may go into Ketab Khan.
# (looks into the library's text, so it works for the Mac, Android and Windows files alike)
set -euo pipefail
[ "$#" -gt 0 ] || { echo "usage: check_engines.sh FILE..." >&2; exit 2; }
BAD='OneDsTelemetry|telemetry_1ds|1DS Java HttpClient|Microsoft12Applications6Events|OneCollector|events\.data\.microsoft\.com|NSURLSession|WINHTTP\.dll|WININET\.dll|WS2_32\.dll|curl_easy_perform'
for f in "$@"; do
  [ -s "$f" ] || { echo "check_engines: $f is missing or empty" >&2; exit 1; }
  found="$(LC_ALL=C grep -a -o -i -E "$BAD" "$f" | sort -u | head -5 | tr '\n' ' ' || true)"
  if [ -n "$found" ]; then echo "REFUSED: $f can report or reach a network ($found)" >&2; exit 1; fi
  echo "OK   [no reporting code]: $(basename "$f")"
done
