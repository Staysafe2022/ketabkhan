#!/bin/bash
# The translation engine for Hy-MT3: llama.cpp's core and processor back end with native/llm_shim.cpp, as one library that shows
# nothing but the shim's functions. No CMake; no server, no network code, no graphics code is compiled.
#   tools/build_llm.sh mac       -> vendor/lib/libkhana_llm.dylib
#   tools/build_llm.sh android   -> android/build/llm/libkhana_llm_base.so (any arm64 phone) and libkhana_llm_dot.so (for processors
#                                   with the dot-product instructions, about 2018 on: faster). The app picks one when it starts.
#   tools/build_llm.sh windows   -> target/llm/windows/khana_llm_base.dll (any 64-bit PC since about 2009) and khana_llm_avx2.dll (since
#                                   about 2013-2017: much faster). In Git Bash with LLVM and Microsoft's C++ tools (GitHub's computers).
# Source: https://github.com/ggml-org/llama.cpp, tag v1.2.0 (MIT), unpacked in vendor/llama.cpp or named by KHANA_LLAMA_SRC.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
L="${KHANA_LLAMA_SRC:-$ROOT/vendor/llama.cpp}"
[ -f "$L/include/llama.h" ] || { echo "llama.cpp's source is not in $L" >&2; exit 1; }
BUILD="$ROOT/target/llm"
GEN="$BUILD/gen"
mkdir -p "$GEN"
ARCH=arm; [ "${1:-}" = windows ] && ARCH=x86
v() { grep -m1 "set(GGML_VERSION_$1" "$L/ggml/CMakeLists.txt" | grep -o '[0-9]\+' | tail -1; }
VER="$(v MAJOR).$(v MINOR).$(v PATCH)"
sed -e "s/@GGML_VERSION_MAJOR@/$(v MAJOR)/g;s/@GGML_VERSION_MINOR@/$(v MINOR)/g;s/@GGML_VERSION_PATCH@/$(v PATCH)/g;s/@GGML_VERSION@/$VER/g;s/@GGML_BUILD_COMMIT@/release/g;s/@GGML_COMMIT@/release/g;s/@[A-Z_]*@/0/g" "$L/ggml/src/ggml-version.h.in" > "$GEN/ggml-version.h"
sed -e "s/@LLAMA_VERSION@/1.2.0/g;s/@[A-Z_]*@/0/g" "$L/src/llama-version.h.in" > "$GEN/llama-version.h"
FILES=$(cd "$L" && ls ggml/src/{ggml.c,ggml.cpp,ggml-alloc.c,ggml-backend.cpp,ggml-backend-meta.cpp,ggml-opt.cpp,ggml-threading.cpp,ggml-quants.c,gguf.cpp,ggml-backend-dl.cpp,ggml-backend-reg.cpp} \
  ggml/src/ggml-cpu/*.c ggml/src/ggml-cpu/*.cpp ggml/src/ggml-cpu/amx/*.cpp ggml/src/ggml-cpu/tiled/*.cpp ggml/src/ggml-cpu/llamafile/*.cpp \
  ggml/src/ggml-cpu/arch/$ARCH/quants.c ggml/src/ggml-cpu/arch/$ARCH/repack.cpp src/*.cpp src/models/*.cpp)
COMMON=(-O3 -fPIC -fvisibility=hidden -ffunction-sections -fdata-sections -fstack-protector-strong -D_FORTIFY_SOURCE=2 -w
  "-ffile-prefix-map=$L=/llama.cpp" "-ffile-prefix-map=$ROOT=/khana"
  -DNDEBUG -DGGML_USE_CPU -DGGML_USE_CPU_REPACK -DGGML_SCHED_MAX_COPIES=1 -DGGML_USE_LLAMAFILE -D_GNU_SOURCE -D_DARWIN_C_SOURCE
  "-I$GEN" "-I$L/include" "-I$L/src" "-I$L/ggml/include" "-I$L/ggml/src" "-I$L/ggml/src/ggml-cpu")

# objects NAME CC CXX FLAGS...: compiles everything into $O (again only what is newer than its object; other flags have a folder of their own)
objects() {
  local name=$1 cc=$2 cxx=$3 f o mk
  shift 3
  O="$BUILD/$name-$(printf '%s\n' "$cc" "$*" "${COMMON[*]}" | shasum -a 256 | cut -c1-12)"
  mkdir -p "$O"
  mk="$O/objects.mk"
  {
    printf 'F := %s\nall:' "$(printf '%q ' "${COMMON[@]}" "$@")"
    for f in $FILES; do printf ' %s.o' "${f//\//_}"; done
    printf ' shim.o\n'
    for f in $FILES; do
      o="${f//\//_}.o"
      case "$f" in
        # (these open the model: native/llm_slice.h)
        ggml/src/ggml.c) printf '%s: %q %q\n\t%q -std=c11 $(F) -include %q -c %q -o $@\n' "$o" "$L/$f" "$ROOT/native/llm_slice.h" "$cc" "$ROOT/native/llm_slice.h" "$L/$f" ;;
        ggml/src/gguf.cpp | src/llama-mmap.cpp) printf '%s: %q %q\n\t%q -std=c++17 $(F) -include %q -c %q -o $@\n' "$o" "$L/$f" "$ROOT/native/llm_slice.h" "$cxx" "$ROOT/native/llm_slice.h" "$L/$f" ;;
        *.c) printf '%s: %q\n\t%q -std=c11 $(F) -c %q -o $@\n' "$o" "$L/$f" "$cc" "$L/$f" ;;
        *) printf '%s: %q\n\t%q -std=c++17 $(F) -c %q -o $@\n' "$o" "$L/$f" "$cxx" "$L/$f" ;;
      esac
    done
    printf 'shim.o: %q\n\t%q -std=c++17 $(F) -c %q -o $@\n' "$ROOT/native/llm_shim.cpp" "$cxx" "$ROOT/native/llm_shim.cpp"
  } > "$mk"
  make -s -C "$O" -f objects.mk -j"${KHANA_JOBS:-$(sysctl -n hw.ncpu)}" all
}

OUT=()
case "${1:-}" in
mac)
  objects mac clang clang++ -arch arm64 -mmacosx-version-min=13.0 -mcpu=apple-m1 -ftrivial-auto-var-init=zero -D_LIBCPP_HARDENING_MODE=_LIBCPP_HARDENING_MODE_FAST
  mkdir -p "$ROOT/vendor/lib"
  so="$ROOT/vendor/lib/libkhana_llm.dylib"
  clang++ -arch arm64 -mmacosx-version-min=13.0 -dynamiclib -Wl,-dead_strip -Wl,-x -install_name @rpath/libkhana_llm.dylib "$O"/*.o -framework Foundation -o "$so"
  codesign -f -s - "$so" 2>/dev/null
  OUT+=("$so")
  ;;
android)
  TC="$ROOT/android/toolchain/ndk-x/android-ndk-r27c/toolchains/llvm/prebuilt/darwin-x86_64/bin"
  mkdir -p "$ROOT/android/build/llm"
  printf '{ global: khana_llm_*; local: *; };\n' > "$GEN/exports.map"
  for kind in base:armv8-a dot:armv8.2-a+dotprod+fp16; do
    n=${kind%%:*}
    objects "android-$n" "$TC/aarch64-linux-android26-clang" "$TC/aarch64-linux-android26-clang++" "-march=${kind#*:}" -mbranch-protection=standard -ftrivial-auto-var-init=zero -D_LIBCPP_HARDENING_MODE=_LIBCPP_HARDENING_MODE_FAST
    so="$ROOT/android/build/llm/libkhana_llm_$n.so"
    # (16 KB pages: as in build.rs)
    "$TC/aarch64-linux-android26-clang++" -shared -static-libstdc++ -Wl,--gc-sections -Wl,--exclude-libs,ALL "-Wl,--version-script=$GEN/exports.map" -Wl,-z,max-page-size=16384 -Wl,-z,relro -Wl,-z,now \
      "-Wl,-soname,libkhana_llm_$n.so" "$O"/*.o -llog -o "$so"
    "$TC/llvm-strip" --strip-unneeded "$so"
    OUT+=("$so")
  done
  ;;
windows)
  # (no make there: one compiler for each file, as many at a time as the computer has processors; -fPIC and the like are not for Windows.
  #  Git Bash must not take «/OPT:REF» for a file name.)
  export MSYS2_ARG_CONV_EXCL="*"
  # (Microsoft's C++ headers take only a clang of about their own age, and the one in PATH can be older: Visual Studio's own clang fits its
  #  headers. The first one that compiles a small file is used.)
  VS="$("/c/Program Files (x86)/Microsoft Visual Studio/Installer/vswhere.exe" -latest -products "*" -property installationPath | tr -d '\r')"
  printf '#include <filesystem>\n#include <vector>\nint main() { return 0; }\n' > "$GEN/probe.cpp"
  found=
  for d in "$(cygpath -u "$VS")/VC/Tools/Llvm/x64/bin" "/c/Program Files/LLVM/bin"; do
    [ -x "$d/clang++.exe" ] || { echo "no clang in $d"; continue; }
    echo "$d: $("$d/clang++.exe" --version | head -1)"
    if [ -z "$found" ] && "$d/clang++.exe" --target=x86_64-pc-windows-msvc -std=c++17 -w -c "$(cygpath -m "$GEN/probe.cpp")" -o "$(cygpath -m "$GEN/probe.o")" 2>/dev/null; then found="$d"; fi
  done
  [ -n "$found" ] || { echo "no clang here fits Microsoft's C++ headers" >&2; exit 1; }
  echo "used: $found"
  export PATH="$found:$PATH"
  P="$(cygpath -m "$ROOT")"; W="$(cygpath -m "$L")"; G="$(cygpath -m "$GEN")"
  mkdir -p "$BUILD/windows"
  for kind in base:x86-64-v2 avx2:x86-64-v3; do
    n=${kind%%:*}
    O="$BUILD/windows/$n"
    mkdir -p "$O"
    export O P W G MARCH="${kind#*:}"
    one() {
      local f="$1" std=c++17 cc=clang++ src
      case "$f" in *.c) std=c11 cc=clang ;; esac
      src="$W/$f"; [ "$f" = shim ] && src="$P/native/llm_shim.cpp"
      "$cc" --target=x86_64-pc-windows-msvc -fms-runtime-lib=dll -std=$std "-march=$MARCH" -O3 -w -ferror-limit=3 -Xclang -cfguard -DNDEBUG -DGGML_USE_CPU -DGGML_USE_CPU_REPACK -DGGML_SCHED_MAX_COPIES=1 -DGGML_USE_LLAMAFILE \
        -D_CRT_SECURE_NO_WARNINGS -DNOMINMAX -DWIN32_LEAN_AND_MEAN -D_USE_MATH_DEFINES -D_WIN32_WINNT=0x0A00 "-ffile-prefix-map=$W=/llama.cpp" "-ffile-prefix-map=$P=/khana" \
        "-I$G" "-I$W/include" "-I$W/src" "-I$W/ggml/include" "-I$W/ggml/src" "-I$W/ggml/src/ggml-cpu" -c "$src" -o "$(cygpath -m "$O")/${f//\//_}.o"
    }
    export -f one
    printf '%s\n' $FILES shim | xargs -P "$(nproc)" -I{} bash -c 'one "{}"'
    dll="$BUILD/windows/khana_llm_$n.dll"
    clang++ --target=x86_64-pc-windows-msvc -fms-runtime-lib=dll -fuse-ld=lld -shared -Wl,/OPT:REF,/OPT:ICF,/DYNAMICBASE,/HIGHENTROPYVA,/guard:cf,/CETCOMPAT "$(cygpath -m "$O")"/*.o -ladvapi32 -o "$(cygpath -m "$dll")"
    OUT+=("$dll")
  done
  ;;
*)
  echo "usage: build_llm.sh mac | android | windows" >&2
  exit 2
  ;;
esac
for f in "${OUT[@]}"; do
  if LC_ALL=C grep -q -a "$HOME" "$f"; then echo "A PATH OF THIS COMPUTER IS IN $f" >&2; exit 1; fi
  ls -la "$f"
done
bash "$ROOT/tools/check_engines.sh" "${OUT[@]}"
