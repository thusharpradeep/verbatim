#!/bin/sh
# Makes words.dll. See README.md for what the three variables are.
set -e
cd "$(dirname "$0")"
here=$PWD; out=${OUT:-$here/words.dll}; t=$(mktemp -d); cd "$t"
x=x86_64-w64-mingw32
for d in ggml ggml-base ggml-cpu; do
  { echo "LIBRARY $d.dll"; echo EXPORTS; $x-objdump -p "$ENGINE/$d.dll" | sed -n '/\[Ordinal\/Name Pointer\] Table/,/^$/p' | awk '/\] /{print $NF}' | grep -E '^g[a-z0-9_]+$'; } > $d.def
  $x-dlltool -d $d.def -l lib$d.a
done
printf 'LIBRARY api-ms-win-crt-math-l1-1-0.dll\nEXPORTS\n%s\n' "$(echo sin cos log exp pow sqrt sinf cosf logf expf powf sqrtf log10 log10f log1p log1pf round roundf lround lroundf lrint lrintf ceil floor ceilf floorf | tr ' ' '\n')" > m.def
$x-dlltool -d m.def -l libucrtmath.a
s=$CRISPASR/src
for f in "$here/words.cpp" $s/align.cpp $s/core/mel.cpp $s/core/gguf_loader.cpp $s/crispasr_imatrix.cpp; do
  $x-g++ -O2 -std=c++17 -mavx2 -ffp-contract=off -DGGML_SHARED -DGGML_BACKEND_SHARED -I$s -I$s/../include -I$GGML/include -I$GGML/src -c "$f" -o "$(basename "$f" .cpp).o"
done
printf 'EXPORTS\nwords_open\nwords_close\nwords_read\nwords_free\nwords_near_tie\nwords_alone\nwords_rounding\n' > e.def
$x-g++ -shared -s -o words.dll *.o e.def -L. -lucrtmath -lggml -lggml-base -lggml-cpu -static -static-libgcc -static-libstdc++
for f in log logf cos exp; do
  $x-objdump -p words.dll | sed -n '/api-ms-win-crt-math/,/DLL Name/p' | grep -qw $f || { echo "$f does not come from Windows"; exit 1; }
done
cp words.dll "$out"; cd /; rm -r "$t"; sha256sum "$out"
