# Verbatim

Turns recordings and videos into transcripts with speakers, and checks transcripts somebody else made. It works on your own computer: recordings never leave it.

## Install

1. Open **Releases** on the right and download `Verbatim-Setup.exe`.
2. Run it. Windows may say it does not know the publisher, because the file is not signed: choose **More info**, then **Run anyway**.
3. Verbatim opens and downloads its speech files once, about 4 GB. You can pause it, and it carries on where it stopped. You can start as soon as the first two files are ready.

You need Windows 10 or 11 (64-bit), 5 GB of free space and 8 GB of memory (16 GB is better). A separate graphics card makes it faster and is used automatically.

## What it does

- **Transcript:** drop a recording or a video. You get the words, who said them and when. Unsure places are numbered and marked yellow; *Check the next one* plays them one by one.
- **People talking at once:** the deep check listens once for each person and offers the lines it finds.
- **Check a transcript:** give it a Word file, a text file or pasted text, the recording and, if you like, a Word template. It corrects small mistakes, asks about everything that matters and saves a new Word file. The original is not changed.
- **Saves as** Word, plain text or subtitles.

It makes mistakes, more of them with noise and distant voices. Listen to the whole recording before you rely on a transcript.

## Privacy

The internet is used only to download the speech files from huggingface.co. Transcripts are kept in `%LOCALAPPDATA%\Verbatim Studio`, locked to your Windows account. Uninstalling leaves that folder; delete it yourself if you no longer need the transcripts.

## Speech files

| File | Job |
|---|---|
| Cohere Transcribe 2 | writes the words |
| NVIDIA Nemotron 3 | tells up to 8 voices apart |
| WeSpeaker ResNet293 | voice matching when you set the number of speakers |
| Whisper large-v3-turbo | second listen, and Malayalam, Hindi, Tamil and Kannada |
| DiCoW v3.3 | deep check |

Licences of these and of the other parts are in [THIRD-PARTY.md](THIRD-PARTY.md). Notes for changing the code are in [CLAUDE.md](CLAUDE.md).
