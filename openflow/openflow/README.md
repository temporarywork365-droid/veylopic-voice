# OpenFlow

OpenFlow is a free, open-source dictation app for laptops. Hold a hotkey,
speak, release, and cleaned text is typed into the app under your cursor —
mail, chat, documents, or a code editor.

Speech recognition runs on your computer with [TinyASR](https://github.com/dkaraush/tinyasr).
Audio never leaves the device.

![OpenFlow icon](src-tauri/icons/128x128.png)

![OpenFlow home](docs/screenshots/home.jpg)

## Features

- Global push-to-talk hotkey (default `Ctrl+Space`) and a toggle mode
- Floating recording pill with a live waveform and streaming preview
- Paste at the cursor, then restore the previous clipboard; typing is the fallback
- On-device cleanup: filler words, spoken corrections, simple formatting
- Optional rewrite with your own OpenAI-compatible API key (off by default)
- Settings for hotkey, microphone, language, packs, cleanup, and launch at login
- Local history with search, copy, and delete
- Personal dictionary: TinyASR context biasing plus replacement phrases
- First-run setup for microphone access, language, pack download, and a sample dictation

English and Hindi packs are offered during setup. Other TinyASR packs
(about 30–38 MB each) download from Settings when you need them.

## Privacy

Dictation audio is processed on the laptop CPU. OpenFlow does not upload
recordings. Language packs are downloaded from Hugging Face on first use.
If you turn on AI rewrite and add a key, only the finished text is sent to
the endpoint you choose.

## Install

Download the installer for your system from the GitHub Releases page.

### Windows

Run the `.msi` or `.exe` installer. Unsigned builds may show SmartScreen:
choose **More info**, then **Run anyway**.

### macOS

Open the `.dmg` and drag OpenFlow to Applications. Unsigned builds are
blocked by Gatekeeper: right-click the app, choose **Open**, then confirm.
Grant Microphone access, and grant Accessibility so OpenFlow can paste into
other apps.

### Linux

```bash
chmod +x OpenFlow_*.AppImage
./OpenFlow_*.AppImage
```

Or install the `.deb`:

```bash
sudo apt install ./OpenFlow_*.deb
```

You need a working microphone and, on X11, permission for the app to
simulate paste. Wayland support depends on the compositor.

## Screenshots

| Overlay | Settings |
| --- | --- |
| ![Recording overlay](docs/screenshots/overlay.jpg) | ![Settings](docs/screenshots/settings.jpg) |

| Onboarding | History |
| --- | --- |
| ![Onboarding](docs/screenshots/onboarding.jpg) | ![History](docs/screenshots/history.jpg) |

## How to use

1. Finish the first-run setup and download a language pack.
2. Click into any text field.
3. Hold `Ctrl+Space`, speak, then release.
4. The cleaned sentence is inserted at the cursor.

Change the hotkey or switch to toggle mode in Settings. `Alt+Space` is a
useful alternative when `Ctrl+Space` is taken by an input method.

## Build from source

```bash
# Ubuntu / Debian
sudo apt-get install -y libwebkit2gtk-4.1-dev libgtk-3-dev \
  libayatana-appindicator3-dev librsvg2-dev libasound2-dev libxdo-dev libssl-dev

npm install
npm run tauri build
```

For development:

```bash
npm run tauri dev
```

Cleanup tests:

```bash
cd src-tauri && cargo test --lib cleanup
```

## Language notes

See [docs/LANGUAGE_TESTS.md](docs/LANGUAGE_TESTS.md) for English, Hindi, and
Hinglish results. On the test VM, release-to-insert latency was about
0.7 s for English and 0.9 s for Hindi and Hinglish. Hinglish works best
with the Hindi pack: English words are kept in Latin script inside a
Devanagari sentence. The English pack does not handle mixed Hindi speech.

TinyASR recognizes one language at a time. Auto-detect uses the tinylid
model, then loads the matching pack.

## Releasing

Push a tag such as `v0.1.0`. GitHub Actions builds:

- Windows `.msi` and `.exe`
- macOS `.dmg` (universal)
- Linux `.AppImage` and `.deb`

and attaches them to the GitHub Release. Builds are unsigned unless you add
signing secrets to the repository.

## License

OpenFlow is MIT licensed. See [LICENSE](LICENSE).

TinyASR code and weights are Apache 2.0. See [NOTICE](NOTICE) and
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
