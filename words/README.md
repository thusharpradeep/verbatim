# words.dll

Reads eight clips at once on the graphics card with the Cohere model, and gives for each clip what CrispASR gives when it reads that clip alone. The app compares the two ways on every computer before it uses this (`trial` in `src/worker.rs`).

`words.cpp` includes `src/cohere_v2.cpp` of [CrispASR](https://github.com/CrispStrobe/CrispASR) 0.8.61 (MIT) unchanged. `build.sh` makes the Windows library with MinGW against the `ggml*.dll` files of the same version:

    CRISPASR=<clone of CrispASR at v0.8.61> GGML=<clone of its ggml at the commit it names> ENGINE=<engine/gpu> words/build.sh

Two things decide whether the result is exactly the same:

- The mathematical functions (`log`, `cos`, ...) must come from Windows (`api-ms-win-crt-math-l1-1-0.dll`), as in the official library. MinGW's own ones round differently. `build.sh` stops if they do not.
- No fused multiply-add in this part (`-ffp-contract=off`), because the official library has none here.
