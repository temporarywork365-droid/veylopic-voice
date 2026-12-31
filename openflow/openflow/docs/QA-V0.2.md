# OpenFlow 0.2 — Verification, 31 December 2026

Source baseline: temporarywork365-droid/openflow, commit e93e34b068b26efea594d123230caed6360fd2e6. Original checkout and remote unchanged.

## Verified

- TypeScript typecheck and Vite production build succeeded. The build includes the main view and overlay with local fonts and no remote script dependency.
- 46/46 browser UI regressions passed using the actual production frontend with a synthetic native IPC bridge. This includes the reproduced v0.1 onboarding double-download problem: no implicit download and exactly one command per required pack; continues disabled before/during download. The dialog tests pass synthetic paths to the native command, not real OS dialogs.
- 21/21 Rust core tests passed against the real application source modules (catalog, cleanup, model import/download, settings migration, history, rewrite-off, and TinyASR recognition). The Tauri progress emitter is stubbed solely for this isolated suite; all audio decoding, SHA-256/gzip, SQLite and native recognition logic are real.
- Actual pinned TinyASR native speech recognition: English, Hindi, Hinglish WAV files transcribed. English used the en-ru-uk pack rather than the v0.1 default en-es-it-pt, proving fallback from the previously downloaded alternative English pack. Hindi/Hinglish output was identical with three seconds of extra silence. Silence-only clips returned no text. No physical microphone, remote API or paid service used.
- Legacy plaintext API-key settings migrated to scrubbed on-disk settings. API key is session-only, no credential value returned from settings to the frontend. Invalid model fixture rejected without marking installed.
- Real local HTTP Range test resumed an existing partial gzip from its exact byte offset, recovered the expected SHA-256 and decompressed bytes, and deleted partial only after success. Live Hugging Face pause/resume support still depends on the server.
- 25 pinned upstream TinyASR source/header/license/README files checked against Git blob hashes before bundling, all unchanged.
- Browser layouts reviewed at 1100×780, 860×640 and 420×820. UI preview screenshots are from the production UI using synthetic test data; no native OS claims.

## Remaining release gates

Full Tauri GUI compile was attempted with Rust 1.101.0. Dependency resolution succeeded, but the isolated Linux cloud lacked GLib/GTK/WebKit development libraries; native desktop checks cannot complete there. Windows device was inspected, Node/Git existed but Rust toolchain was missing. No Windows installer was compiled or signed. The following are **not verified**: physical microphone, global shortcut registration/rollback on Windows/macOS, target-app acceptance of simulated typing, clipboard behavior with real rich content, native open/save dialogues, unsigned installer creation and actual CI run. Source includes workflow preparation; do not claim the workflow passed.

Before public release: run desktop-check on Windows, launch unsigned build in disposable text editor, test microphone and global hold/toggle, cancel, silence, rapid hotkey, wrong shortcut, Japanese/other pack selection and rich clipboard with Type mode. Do not test in live messages or passwords. Review third-party sample attribution for redistribution; no new paid provider or integrations activated.
