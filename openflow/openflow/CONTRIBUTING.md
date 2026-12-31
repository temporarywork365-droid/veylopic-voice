# Contributing to OpenFlow

Thanks for helping. OpenFlow is a laptop dictation app: hold a hotkey, speak,
and cleaned text is typed into the focused field. Speech stays on the device.

## Development

Requirements:

- Node.js 20+
- Rust 1.92+
- Platform libraries for Tauri v2 (see the README)

```bash
npm install
npm run tauri dev
```

Cleanup and correction logic lives in `src-tauri/src/cleanup.rs`. Run its tests with:

```bash
cd src-tauri
cargo test --lib cleanup
```

## Pull requests

- Keep the UI original. Do not copy another product's layout, icons, or copy.
- Do not add telemetry.
- Language packs must stay download-on-demand, with checksums.
- Describe user-facing changes in the pull request.

## License

By contributing, you agree that your contributions are licensed under the MIT License.
