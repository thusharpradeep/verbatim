# Verbatim

Turns recordings and videos into transcripts with speakers, and checks transcripts somebody else made. It works on your own computer: recordings never leave it.

**How to use it:** [user manual](MANUAL.md), also as a [PDF](Verbatim-Manual.pdf). You can give the manual to ChatGPT, Claude or another assistant and ask it questions. Never give it recordings or transcripts.

## Install

1. Open **Releases** on the right and download `Verbatim-Setup.exe`.
2. Run it. Windows may say it does not know the publisher, because the file is not signed: choose **More info**, then **Run anyway**.
3. Verbatim opens and downloads its speech files once, about 4 GB. You can pause it, and it carries on where it stopped. You can start as soon as the first two files are ready.

After that Verbatim updates itself. If you have version 1.2.0 or older, install the newest one by hand once.

You need Windows 10 or 11 (64-bit), 5 GB of free space and 8 GB of memory (16 GB is better). A separate graphics card makes it faster and is used automatically.

## What it does

- **Transcript:** drop a recording or a video. You get the words, who said them and when. Unsure places are numbered and marked. They open by themselves while you listen, or *Check the next one* plays them one by one. They come in three kinds, each with its own colour: words, speakers and full stops.
- **People talking at once:** the deep check listens once for each person and offers the lines it finds.
- **Check a transcript:** give it a Word file, a text file or pasted text, the recording and, if you like, a Word template. It corrects small mistakes, asks about everything that matters and saves a new Word file. The original is not changed.
- **House style:** commas around um and uh, " - " where a thought breaks off, two spaces after a sentence, three sentences to a paragraph, raised letters in 13th. Older transcripts get it when you open them, without listening again.
- **File types:** each kind of file has its own marks for what cannot be heard and for people who talk over each other.
- **Foot pedal:** choose *Foot pedal* and press each pedal once to make it Rewind, Play or Forward. Any USB pedal that Windows sees as buttons works, also while another window is in front.
- **Two laptops:** one does the heavy work, the other is used. See below.
- **Updates itself:** it looks for a new version when it starts, gets it in the background and installs it at the next start, or at once with *Update now*. You can switch this off in the settings.
- **Saves as** Word, plain text or subtitles. Every change is saved by itself, and Ctrl+S also updates the Word file.

It makes mistakes, more of them with noise and distant voices. Listen to the whole recording before you rely on a transcript.

## Two laptops

Use this when the laptop you sit at is too slow. Finished transcripts are kept on that laptop, with their sound, so the other one is only needed for new ones. Connect both with a network cable, directly or through the router. Wi-Fi works too, but large videos take longer. Both need the same version of Verbatim. Each updates itself, and the first page says so if the versions are different.

1. On the laptop that does the work: **Two laptops**, then **This laptop does the work**. Windows asks once whether to let the other one in: choose Yes. A code of six digits appears.
2. On the laptop you sit at: **Two laptops** (or **Use another laptop** on the first page), then **I sit at this laptop**. Type the code.

The second laptop needs none of the speech files. Afterwards both find each other by themselves. Keep Verbatim open and the lid up on the one that works; set Windows to do nothing when the lid closes if you want it shut.

The laptop that works shows what it is doing and how long it still takes, also on its icon in the taskbar.

With both Wi-Fi and a cable, Verbatim uses the quicker one. If one of them goes, it carries on over the other, and a recording that was being sent goes on where it stopped. If both are gone, the work itself carries on, and so can you: every finished transcript can be opened, changed and saved without the other laptop. Your changes are copied to it when it is back.

## Privacy

The internet is used for two things only: to download the speech files from huggingface.co, and to look for a new version of Verbatim on GitHub and download it. Nothing about you, your recordings or your transcripts is sent. An update is installed only if it matches the checksum GitHub gives for it. That also means: whoever can publish a release in this repository can put a program on every computer that runs Verbatim. Keep two-factor login on for that GitHub account.

Everything between two laptops is encrypted, and only a laptop that was given the code can connect. Transcripts are kept in `%LOCALAPPDATA%\Verbatim Studio`, locked to your Windows account. The sound of recent recordings (the last 40, up to 6 GB) is kept there as well, so that they play at once, and recordings sent by another laptop. With two laptops, both keep a copy of the transcript and its sound. All of this goes when you delete the transcript. These sound files are not locked. Uninstalling leaves that folder; delete it yourself if you no longer need the transcripts.

## Speech files

| File | Job |
|---|---|
| Cohere Transcribe 2 | writes the words |
| NVIDIA Nemotron 3 | tells up to 8 voices apart |
| WeSpeaker ResNet293 | voice matching when you set the number of speakers |
| Whisper large-v3-turbo | second listen, and Malayalam, Hindi, Tamil and Kannada |
| DiCoW v3.3 | deep check |

Licences of these and of the other parts are in [THIRD-PARTY.md](THIRD-PARTY.md). Notes for changing the code are in [CLAUDE.md](CLAUDE.md).
