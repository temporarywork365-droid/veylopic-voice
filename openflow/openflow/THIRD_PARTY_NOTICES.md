# Third-party notices

Veylopic Voice / former OpenFlow-specific newly licensed material from v0.2.3 is subject to the Personal Use License. Earlier MIT grants remain valid. The following third-party components retain their independent licenses without additional restriction.

## TinyASR

- Project: TinyASR
- Authors: Dmytro Karaush / Telegram
- Source: https://github.com/dkaraush/tinyasr
- Models: https://huggingface.co/TelegramMessenger/TinyASR
- License: Apache License 2.0
- Code revision: `c2e03f26442ab2e4b9e14c3919a85eede2f86d84`
- Model revision: `0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239`

The Apache 2.0 license text is in `third_party/tinyasr/LICENSE`.

TinyASR models were trained primarily on YODAS v3 (ESPnet), which is
licensed under Creative Commons Attribution 3.0. See the YODAS dataset card
for per-source attribution.

## Silero VAD

- Project: Silero VAD
- Source: https://github.com/snakers4/silero-vad
- License: MIT
- Use: voice activity detection inside TinyASR

## Fonts

- Fraunces, Source Sans 3, and Noto Sans Devanagari, via Fontsource
- License: SIL Open Font License 1.1

## Sample audio used for the in-app try-out

- `resources/samples/english.wav`: excerpt of the public-domain JFK inaugural
  sample distributed with whisper.cpp
- `resources/samples/hindi.wav`: FLEURS Hindi test clip (CC BY 4.0, Google)
- `resources/samples/hinglish.wav`: MUCS 2021 Hindi-English sample
  (CC BY-SA 4.0)

## Tauri and other crates

Tauri, cpal, rusqlite, and the other Rust and JavaScript dependencies keep
their own licenses (MIT, Apache-2.0, BSD, and similar). See each package
for details.
