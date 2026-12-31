# Veylopic Voice 0.2.4 — Voice workspace

Formerly OpenFlow. An independent local-first, source-available Tauri desktop dictation app. Hold the global shortcut in a target app, speak, then release. Or record **inside Veylopic Voice** and review your editable draft before copying/exporting. English, Hindi and Hinglish use Telegram's TinyASR on the CPU. Audio does not leave the computer.

**Free for personal use only. Commercial use requires prior written permission for project-specific material licensed from v0.2.3.** Previously MIT-licensed material and independent third-party license rights remain intact. See [LICENSE](LICENSE).

## What's new

- 0.2.4: Veylopic Voice branding; existing app-data identifier remains for compatibility. Global dictation defaults to draft review; automatic input is optional for this session only, with an explicit focus-risk warning. Existing licence terms remain unchanged.

- 0.2.3: Personal-use license applies to newly licensed project-specific material; no change to speech engine or startup behavior.

- 0.2.2: Desktop startup state is registered before loading either webview. Actual native frontend completion is checked by the Windows workflow, including settings, model catalog, event listeners and a readiness IPC acknowledgement. Physical microphone and external app typing still require real device tests.

- 0.2.1: Neutral black/white themes, monochrome mark and overlay, smooth navigation and control transitions. Reduced-motion preference disables animations.

- Refined light/dark workspace, live waveform, clear recording/processing/dispatch states, editable transcript, restore/copy/clear and safe new-file TXT export.
- English, Hindi/Hinglish and automatic language shortcuts; two honest local cleanup presets. Optional rewrite is off by default.
- Explicit first-run downloads, single-flight model operations, resume from a partial download when the server supports HTTP ranges, pause, SHA-256 checks, and local compressed model import.
- Sample and WAV transcription stay local and never send simulated keystrokes to another application. WAV input limited to ten minutes. MP3/SRT and word timestamps are not yet supported.
- Recording cancellation, serialized capture/finalization, bounded audio buffer, hotkey replacement without removing the previous working shortcut, and text-only clipboard safeguards. Review is the default at every launch. Input dispatch is not proof that another app accepted the text.
- History pause/resume, search, copy/open draft/delete, custom dictionary and replacement phrases.
- Optional cloud text rewrite is session-only. The key is not written to disk or echoed back into the UI. Legacy saved plaintext keys are removed on migration; users must re-enter them if desired. Only microphone text is eligible for a configured rewrite. No provider is endorsed.
- Pinned Apache-2.0 TinyASR source is vendored from the verified commit c2e03f26442ab2e4b9e14c3919a85eede2f86d84 to avoid cloning its huge model repository during Rust builds. Model catalog remains pinned to Hugging Face revision 0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239.
 
## Build

**Windows:** Node.js 24 LTS, Rust stable (at least 1.97 to satisfy the locked dependency graph), Microsoft Visual Studio C++ build tools with Windows SDK, and WebView2. See the official [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/). Windows CI checks the production frontend, backend suites and three native startup handshakes. Physical-device testing is separate.

```powershell
npm ci
npm run build
npm run tauri dev
# or build unsigned installers:
npm run tauri build -- --bundles nsis,msi
```

Linux prerequisites (Ubuntu/Debian):
```bash
sudo apt-get install -y libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev libasound2-dev libxdo-dev libssl-dev
npm ci
npm run tauri dev
```

macOS also requires microphone and accessibility permissions; see Tauri prerequisites. Do not bypass OS security warnings for unreviewed binaries. The included GitHub Actions workflow prepares unsigned Windows/Linux build artifacts when actually run. No signed installer or release is claimed.

## First run

Select English, Hindi/Hinglish, or Auto-detect; explicitly download required models. In Languages you may import a verified local .gz file (extract the earlier TinyASR ZIP first). Select the specific pack matching its filename. VAD is required; Auto-detect needs language ID. Paragraph model improves formatting. The Hindi/Hinglish option uses the Hindi recognizer; automatic language ID still selects a single language per utterance.

Click the Home microphone to record a draft, and stop/cancel with the same workspace controls. The global hotkey records a draft by default. You may explicitly enable auto-type/paste in Settings for this session only. The receiving field cannot be verified; never change focus while recording or processing. If uncertain, keep review mode and copy the draft manually. Start with a disposable text editor, not a live chat or sensitive form. Do not use global dictation in password fields. Type mode preserves clipboard. Optional paste mode backs up plaintext only; rich clipboard formats cannot be guaranteed. If a target app refuses input, copy manually. No automatic retry after a paste attempt.

History is local SQLite and can be paused or cleared. The transcript box remains in memory even when history is paused. The separate optional cloud rewrite requires explicit enablement and your own endpoint/key; the provider may charge. Do not enable it for confidential content. Model downloads need internet once, but recognition is offline thereafter.

## QA

- `npm run build` is the production frontend gate.
- `qa/ui_test.py` runs browser interaction checks against a deliberately synthetic Tauri bridge. That verifies UI/state/IPC arguments, not physical microphone or cursor insertion.
- `qa/core` compiles actual backend speech, model, cleanup, settings and history modules without the GUI shell; only progress event emission is stubbed. For the real model test, set `OPENFLOW_TEST_WEIGHTS` to a folder containing the exact pinned compressed VAD, paragraph, Hindi and English/Russian/Ukrainian models (no weights bundled).
- Physical microphone, actual global hotkey, cross-app insertion, native pause/resume transport and signed packaging require device/runtime QA. See QA notes. Existing v0.1 language test documentation is historical publisher evidence, not a V2 benchmark.

## Rights

Veylopic Voice (formerly OpenFlow) v0.2.3 and later: [Personal Use License](LICENSE) for newly licensed project-specific material. Free for personal non-commercial use; commercial use requires separate written permission. Prior MIT grants and [v0.2.2 and earlier](LICENSE-MIT-PRIOR) remain unaffected. TinyASR code and model weights: Apache-2.0, Silero VAD: MIT, fonts: OFL; bundled sample clips have separate rights. See NOTICE and THIRD_PARTY_NOTICES.md. Independent project; no affiliation with Telegram, Wispr, or other products named OpenFlow.
