#!/bin/bash
# Builds whisper.cpp's command-line tool for Windows (two flavours: AVX2 and plain), packed for Capsule to carry.
# Voice typing extracts the right one on first use; the speech model itself is downloaded then.
set -e
cd "$(dirname "$0")/.."
TAG=v1.9.5
SRC=target/whisper-src; OUT=target/whisper
mkdir -p "$OUT"
# a change to this script (flags, patches) means a fresh build, even with an old cache around
STAMP=$(sha1sum "$0" | cut -c1-40)
[ "$(cat "$OUT/.stamp" 2>/dev/null)" = "$STAMP" ] || rm -rf "$OUT"/*.z "$OUT"/b-*
[ -d "$SRC/.git" ] || git clone -q --depth 1 --branch $TAG https://github.com/ggml-org/whisper.cpp.git "$SRC"
# older MinGW headers lack the Windows 11 power-throttling names
sed -i 's/^        #if _WIN32_WINNT >= 0x0602$/        #if _WIN32_WINNT >= 0x0602 \&\& defined(THREAD_POWER_THROTTLING_CURRENT_VERSION)/' "$SRC/ggml/src/ggml-cpu/ggml-cpu.c"
# a UTF-8 manifest, so the Russian or French prompt in the command line reaches it intact on any Windows locale
cat > "$SRC/examples/cli/utf8.manifest" <<'M'
<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity type="win32" name="whisper-cli" version="1.0.0.0"/>
  <application xmlns="urn:schemas-microsoft-com:asm.v3"><windowsSettings>
    <activeCodePage xmlns="http://schemas.microsoft.com/SMI/2019/WindowsSettings">UTF-8</activeCodePage>
  </windowsSettings></application>
</assembly>
M
echo '1 24 "utf8.manifest"' > "$SRC/examples/cli/utf8.rc"
grep -q utf8.rc "$SRC/examples/cli/CMakeLists.txt" || printf '\nif (WIN32)\n    target_sources(${TARGET} PRIVATE utf8.rc)\nendif()\n' >> "$SRC/examples/cli/CMakeLists.txt"
cat > "$OUT/mingw.cmake" <<'C'
set(CMAKE_SYSTEM_NAME Windows)
set(CMAKE_SYSTEM_PROCESSOR x86_64)
set(CMAKE_C_COMPILER x86_64-w64-mingw32-gcc-posix)
set(CMAKE_CXX_COMPILER x86_64-w64-mingw32-g++-posix)
set(CMAKE_RC_COMPILER x86_64-w64-mingw32-windres)
set(CMAKE_FIND_ROOT_PATH /usr/x86_64-w64-mingw32)
set(CMAKE_FIND_ROOT_PATH_MODE_PROGRAM NEVER)
set(CMAKE_FIND_ROOT_PATH_MODE_LIBRARY ONLY)
set(CMAKE_FIND_ROOT_PATH_MODE_INCLUDE ONLY)
C
one() {
  local name=$1; shift
  [ -f "$OUT/$name.z" ] && return
  cmake -S "$SRC" -B "$OUT/b-$name" -DCMAKE_TOOLCHAIN_FILE="$PWD/$OUT/mingw.cmake" -DCMAKE_BUILD_TYPE=Release -DBUILD_SHARED_LIBS=OFF \
    -DWHISPER_BUILD_TESTS=OFF -DWHISPER_SDL2=OFF -DWHISPER_CURL=OFF -DGGML_OPENMP=OFF -DGGML_NATIVE=OFF -DGGML_BACKEND_DL=OFF \
    -DCMAKE_EXE_LINKER_FLAGS="-static -static-libgcc -static-libstdc++" "$@" >/dev/null
  cmake --build "$OUT/b-$name" --target whisper-cli -j"$(nproc)" >/dev/null
  x86_64-w64-mingw32-strip -o "$OUT/$name.exe" "$OUT/b-$name/bin/whisper-cli.exe"
  python3 -c "import zlib,sys; open(sys.argv[2],'wb').write(zlib.compress(open(sys.argv[1],'rb').read(),9))" "$OUT/$name.exe" "$OUT/$name.z"
}
one wcli-avx2 -DGGML_AVX=ON -DGGML_AVX2=ON -DGGML_FMA=ON -DGGML_F16C=ON
one wcli-base -DGGML_AVX=OFF -DGGML_AVX2=OFF -DGGML_FMA=OFF -DGGML_F16C=OFF
echo "$STAMP" > "$OUT/.stamp"
ls -l "$OUT"/*.z
