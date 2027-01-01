# Verbatim: notes for coding agents

Rust desktop app. Window: tao + wry (Edge WebView2). Interface: plain HTML/CSS/JS in `ui/`, built into the exe. No Python, no web server. Recordings must never leave the computer. The only network use is `src/fetch.rs`: on request it downloads the fixed files in `models::ALL` from huggingface.co with the curl that is part of Windows, and checks their SHA-256. Do not add any other.

- `src/worker.rs` runs in a child process (`Verbatim.exe --worker task.json`), prints `@@{json}` lines, and exits when its stdin closes. Order: words (Cohere, 28 s clips cut at quiet moments, each read twice), speakers (Nemotron turns), second listen (Whisper, only where a voice has no words), voice matching (WeSpeaker, only if needed).
- Cohere reports no confidence. `assign::doubt` compares the normal reading with one stretched by 5% and marks the words that differ. Do not use Whisper for that comparison: it invents text in heavy noise.
- Faint speech: `worker.rs` re-reads each moment where Nemotron hears a voice but no words were written. Words go in only when Cohere and Whisper agree (`assign::agreement` >= 0.6). Otherwise the row is `[inaudible]` with `guess` set. The interface hides the guess until asked, because seeing a wrong guess makes people hear it.
- `assign::label` gives a short complete reply to the short turn that fits it, even when the main speaker is marked as talking through it.
- Deep check (`src/deep.rs`, `deep/`): DiCoW v3.3 listens once per person to each window of up to 28 s, told by Nemotron who speaks when. `deep.exe` is whisper.cpp 1.8.3 plus our patch. It runs on the processor in its own slot (`Behind` in `app.rs`), after the main worker has exited, and steps aside when another recording starts. `deep::merge` only proposes extra rows; it never changes existing words. Every listen is saved at once in `transcripts/<id>.found` together with what is left (`todo`), so Stop, closing the app or another recording loses nothing. Nemotron's turns are kept in `<id>.turns`; only transcripts made before that need them worked out again. `log.txt` next to the exe holds times and steps, never names or words. A worker that stays silent too long is ended (`Behind::silent`).
- Review moves forward only: `nextDue` starts at the line being checked or the playing position. Editing a marked line counts as checking it. `[inaudible]` is one word in `row.words` (`mute` in `app.js`).
- Do not copy code from the Sondine repository: it is AGPL. The patch follows the Apache-2.0 DiCoW code.
- Video: the `<video>` element is muted and follows the `<audio>` clock (`film` in `app.js`). Formats WebView2 cannot show get a small H.264 copy in the temp folder.
- `src/engine.rs` calls the CrispASR 0.8.61 C interface (`crispasr.dll`). Struct layouts mirror its Python binding `_binding.py`; re-check them before changing the version.
- `src/app.rs` holds every request the interface can make. API errors use the key `error`; never use that key for data.
- Row flags: `words`, `speaker`, `overlap`, `gap`, `recovered`, `deep`. A row needs review while it has flags and `done` is false.
- The text of a row always equals its words joined. `retime()` in `app.js` keeps word times when text is edited.

## Test
`cargo test`. For the interface in a normal browser: `cargo run --release --features dev -- --serve`, then http://127.0.0.1:7878 (needs `engine/` and `models/` next to the exe). `Verbatim.exe --check report.txt` reports whether every bundled part loads. `cargo run --release --example worker -- --worker task.json` runs only the transcriber. Use synthetic clips, never the user's recordings.

## Build
On Windows: `cargo build --release`, then put the exe next to `engine/`, `models/` and `WebView2Loader.dll`. `deep.exe`: see `deep/CMakeLists.txt` (whisper.cpp 1.8.3 with the patch applied). Engine files come from the PyPI Windows wheels of crispasr 0.8.61, onnxruntime 1.32.0, imageio-ffmpeg 0.8.2 and msvc-runtime.

## Release
`installer/build.sh <version>` makes `Verbatim-Setup.exe` from a folder with the finished app (`PKG`) using NSIS. It installs for the current user, adds WebView2 where it is missing and starts `Verbatim.exe --first`, which downloads the speech files. On a computer without a separate graphics card `look_for_card` turns the graphics card options off. The installer is not signed, so Windows SmartScreen warns about it.

## Not proven yet
Accuracy was measured on synthetic voices only. Real body-camera audio will be harder; compare against checked transcripts before relying on it.

## Confidential material
People use this app for confidential interviews. Never ask for real recordings, transcripts or templates, never open or read them, and never copy them into tests, notes or commits. Use made-up text. If the layout of a real template must be known, run a local script that prints only its structure with every letter replaced by x, and let the owner read that output before sharing it.

## Checking an existing transcript
Input: a recording (or a transcript already in the app) plus a Word file, a text file or pasted text, and optionally a Word template that is remembered.
- `src/word.rs`: reads .docx, turns plain text into a small .docx so there is one path, finds speakers and the start of speech in each paragraph, writes either the same file with only the changed words (`export`) or a template filled with the transcript (`fill`, `Plan`). Old .doc files are converted by the installed Word through PowerShell (`old_word`), not tested on a real computer yet.
- `src/proof.rs`: `compare` lines the texts up, `decide` uses the second model. Corrected without asking: small words and other forms of the same word, only when both models agree. Pronouns, negations, yes and no, numbers, names and real words are always asked. `How.strict` keeps ums and repeats; `How.voices` takes the speakers from the recording (used for plain text and templates, `Doc.fresh`).
- `src/spell.rs`: British spelling with -ise. Names keep theirs.
- Interface: `proofBox`, `placeBox`, `whoIs`, `altBar`, `fixes` in `app.js`. The first interviewer is QUESTION, then QUESTION 1, QUESTION 2.
- Places nobody settled stay as the transcript had them; missing lines nobody confirmed are left out.
- Checked with the real models on one made-up 61 second clip: 11 of 11 planted mistakes found, none invented. Not measured on long or noisy recordings.

`engine/deep-gpu.exe` (DiCoW through Vulkan) works on an RTX 3050 4 GB: 327 places of a 210 minute recording in 14 minutes, about 2.6 s each (the processor needed about 20 s in our tests).

## Planned after that
1. USB foot pedal (HID): play while pressed, rewind on release, back and forward pedals. Ask for brand and model.
2. Another laptop on the home network runs the models. Needs pairing and encryption; recordings must not cross the network in the clear.
