#!/bin/bash
# Verifies downloaded Ketab Khan release files against SHA256SUMS.txt and verifies Android APKs
# against the published release certificate fingerprint (android/RELEASE_CERT_SHA256).
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
EXPECTED_CERT_FILE="$ROOT/android/RELEASE_CERT_SHA256"
EXPECTED_CERT="$(tr -d '[:space:]' < "$EXPECTED_CERT_FILE" | tr '[:upper:]' '[:lower:]')"
EXPECTED_CERT_COMPACT="${EXPECTED_CERT//:/}"

sha256_file() {
  if command -v shasum >/dev/null 2>&1; then
    shasum -a 256 "$1" | awk '{print $1}'
  elif command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | awk '{print $1}'
  else
    echo "Neither shasum nor sha256sum found." >&2
    exit 1
  fi
}

find_apksigner() {
  if command -v apksigner >/dev/null 2>&1; then
    command -v apksigner
    return 0
  fi
  local sdk_bt="$ROOT/android/toolchain/sdk/build-tools"
  if [ -d "$sdk_bt" ]; then
    local found
    found="$(find "$sdk_bt" -maxdepth 2 -name apksigner -type f 2>/dev/null | head -n 1)"
    if [ -n "$found" ]; then
      echo "$found"
      return 0
    fi
  fi
  return 1
}

find_aapt2() {
  if command -v aapt2 >/dev/null 2>&1; then
    command -v aapt2
    return 0
  fi
  local sdk_bt="$ROOT/android/toolchain/sdk/build-tools"
  if [ -d "$sdk_bt" ]; then
    local found
    found="$(find "$sdk_bt" -maxdepth 2 -name aapt2 -type f 2>/dev/null | head -n 1)"
    if [ -n "$found" ]; then
      echo "$found"
      return 0
    fi
  fi
  return 1
}

if [ -d "$ROOT/android/toolchain/jdk/jdk-17.0.13+11/Contents/Home" ]; then
  export JAVA_HOME="${JAVA_HOME:-$ROOT/android/toolchain/jdk/jdk-17.0.13+11/Contents/Home}"
  export PATH="$JAVA_HOME/bin:$PATH"
fi

TARGET="${1:-$ROOT/dist}"
APKSIGNER="$(find_apksigner || true)"
AAPT2="$(find_aapt2 || true)"
FAIL=0
SHA_CHECKED=0
APK_CHECKED=0

verify_apk() {
  local apk="$1"
  if [ -z "$APKSIGNER" ]; then
    echo "ERROR: apksigner not found (needed to verify $apk)" >&2
    FAIL=1
    return
  fi
  local out
  if ! out="$("$APKSIGNER" verify -v --print-certs "$apk" 2>&1)"; then
    echo "FAIL [apksigner]: $apk" >&2
    echo "$out" >&2
    FAIL=1
    return
  fi
  local actual
  actual="$(printf '%s\n' "$out" | awk '/Signer #1 certificate SHA-256 digest:/ { print tolower($NF); exit }')"
  if [ -z "$actual" ] || [ "${actual//:/}" != "$EXPECTED_CERT_COMPACT" ]; then
    echo "FAIL [cert mismatch]: $apk (got: ${actual:-missing}, expected: $EXPECTED_CERT_COMPACT)" >&2
    FAIL=1
    return
  fi
  if ! printf '%s\n' "$out" | grep -q "Verified using v2 scheme (APK Signature Scheme v2): true"; then
    echo "FAIL [missing v2 signature]: $apk" >&2
    FAIL=1
    return
  fi
  if ! printf '%s\n' "$out" | grep -q "Verified using v3 scheme (APK Signature Scheme v3): true"; then
    echo "FAIL [missing v3 signature]: $apk" >&2
    FAIL=1
    return
  fi
  if [ -n "$AAPT2" ]; then
    if "$AAPT2" dump badging "$apk" 2>/dev/null | grep -q "application-debuggable"; then
      echo "FAIL [debuggable APK]: $apk" >&2
      FAIL=1
      return
    fi
  fi
  echo "OK   [APK sig v2/v3 + cert]: $(basename "$apk")"
  APK_CHECKED=$((APK_CHECKED + 1))
}

if [ -d "$TARGET" ]; then
  SUMS="$TARGET/SHA256SUMS.txt"
  if [ ! -f "$SUMS" ]; then
    echo "ERROR: SHA256SUMS.txt not found in $TARGET" >&2
    exit 1
  fi
  while IFS= read -r line; do
    [ -z "$line" ] && continue
    expected_hash="$(printf '%s\n' "$line" | awk '{print tolower($1)}')"
    rel_file="$(printf '%s\n' "$line" | sed -E 's/^[0-9a-fA-F]+[[:space:]]+\*?//')"
    full="$TARGET/$rel_file"
    if [ ! -f "$full" ]; then
      echo "SKIP [missing]: $rel_file"
      continue
    fi
    actual_hash="$(sha256_file "$full" | tr '[:upper:]' '[:lower:]')"
    if [ "$actual_hash" != "$expected_hash" ]; then
      echo "FAIL [SHA-256]: $rel_file (got $actual_hash, expected $expected_hash)" >&2
      FAIL=1
    else
      echo "OK   [SHA-256]: $rel_file"
      SHA_CHECKED=$((SHA_CHECKED + 1))
    fi
  done < "$SUMS"

  for apk in "$TARGET"/*.apk; do
    [ -f "$apk" ] || continue
    verify_apk "$apk"
  done
else
  for f in "$@"; do
    if [ ! -f "$f" ]; then
      echo "ERROR: file not found: $f" >&2
      FAIL=1
      continue
    fi
    dir="$(dirname "$f")"
    base="$(basename "$f")"
    if [ -f "$dir/SHA256SUMS.txt" ]; then
      expected_hash="$(awk -v b="$base" '$2 == b || $2 == ("*" b) { print tolower($1); exit }' "$dir/SHA256SUMS.txt")"
      if [ -n "$expected_hash" ]; then
        actual_hash="$(sha256_file "$f" | tr '[:upper:]' '[:lower:]')"
        if [ "$actual_hash" != "$expected_hash" ]; then
          echo "FAIL [SHA-256]: $base" >&2
          FAIL=1
        else
          echo "OK   [SHA-256]: $base"
          SHA_CHECKED=$((SHA_CHECKED + 1))
        fi
      fi
    fi
    case "$f" in
      *.apk) verify_apk "$f" ;;
    esac
  done
fi

if [ "$SHA_CHECKED" -eq 0 ] && [ "$APK_CHECKED" -eq 0 ]; then
  echo "ERROR: no files verified in $TARGET" >&2
  exit 1
fi
if [ "$FAIL" -ne 0 ]; then
  exit 1
fi
echo "Verified $SHA_CHECKED SHA-256 file(s) and $APK_CHECKED APK(s)."
