import { listen } from "@tauri-apps/api/event";
import "./overlay.css";

type OverlayState = {
  visible: boolean;
  recording: boolean;
  level: number;
  preview: string;
  status: string;
};

const pill = document.getElementById("pill")!;
const wave = document.getElementById("wave")!;
const preview = document.getElementById("preview")!;
const status = document.getElementById("status")!;

const bars = 18;
for (let i = 0; i < bars; i++) {
  const b = document.createElement("span");
  wave.appendChild(b);
}

let level = 0.15;
function paint(next: number) {
  level = level * 0.65 + next * 0.35;
  [...wave.children].forEach((node, i) => {
    const wobble =
      0.35 + 0.65 * Math.abs(Math.sin(Date.now() / 180 + i * 0.55));
    const h = 6 + Math.round(22 * Math.min(1, level * wobble + 0.08));
    (node as HTMLElement).style.height = `${h}px`;
  });
}

setInterval(() => paint(level * 0.92), 50);

listen<number>("overlay-level", (event) => {
  paint(event.payload || 0.08);
});

listen<OverlayState>("overlay", (event) => {
  const s = event.payload;
  pill.hidden = !s.visible;
  pill.classList.toggle("recording", s.recording);
  status.textContent = s.status || "Listening";
  preview.textContent = s.preview?.trim()
    ? s.preview
    : s.recording
      ? "Speak naturally"
      : "";
  if (s.level > 0) paint(s.level);
});
