# OpenFlow 0.2.1 — Monochrome and polish

This revision keeps the 0.2 engine and functionality from the tested source baseline. Light/dark UI and floating overlay use neutral black, white and grayscale rather than green. A new monochrome SVG mark is used in the interface. Navigation, controls and theme surfaces transition briefly; the OS reduced-motion preference disables the motion. Native taskbar icon remains the existing app icon.

The 0.2 core suite previously passed 21/21 including real English, Hindi and Hinglish speech samples, local HTTP Range resume, and legacy secret migration. The Windows CI workflow at repository root repeats the native core tests with pinned verified model fixtures, compiles the desktop shell and produces unsigned installers. Windows physical microphone and arbitrary application input still require a real laptop test; an automated build/launch smoke test alone does not prove them.

The browser regression suite uses synthetic desktop IPC. Results and screenshots are included in the downloaded source package; no claim of a successful Windows installer until CI returns one.
