# OpenFlow 0.2.2 — Native desktop startup repair

Version 0.2.1 passed the process-alive smoke test, but a real Windows laptop
displayed `state not managed for field state on command get_settings`.
Tauri's default configured windows can load their JavaScript ahead of setup.
Both windows now use `create: false` and are constructed from their existing
configuration only after the native states are registered. The overlay is
created before the workspace; hidden launch remains supported.

The actual frontend signals completion only after its settings, pack catalog,
rendering, and event subscriptions complete. A test-only CLI flag allows the
native process to atomically emit a local marker containing its PID and version,
without recording or inserting text. Windows CI now requires that handshake
three times, in independent real WebView processes, before installer publication.
A process merely running does not count. The startup error is readable and has
a retry button, with no automatic model downloads.

The build remains unsigned. Actual laptop microphone, global-hotkey and
focused-target insertion testing still needs a participating user. No paid
services or models are added by this repair.
