import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  open as chooseFile,
  save as chooseSaveFile,
} from "@tauri-apps/plugin-dialog";
import "./styles.css";

type Mode = "hold" | "toggle";
type View = "home" | "history" | "dictionary" | "models" | "settings";
type Settings = {
  hotkey: string;
  mode: Mode;
  microphone: string | null;
  language: string;
  fallback_language: string;
  theme: string;
  remove_fillers: boolean;
  spoken_corrections: boolean;
  format_rules: boolean;
  ai_rewrite: boolean;
  ai_endpoint: string;
  ai_model: string;
  ai_key: string;
  ai_key_set?: boolean;
  ai_tone: string;
  launch_at_login: boolean;
  onboarding_done: boolean;
  insert_mode: string;
  history_enabled: boolean;
  dictionary: string[];
  replacements: { from: string; to: string }[];
};
type Pack = {
  id: string;
  label: string;
  file: string;
  languages: string[];
  bytes: number;
  size_label: string;
  kind: string;
  installed: boolean;
  sha256: string;
  partial_bytes?: number;
};
type HistoryItem = {
  id: string;
  created_at: string;
  text: string;
  raw_text: string;
  language: string;
  duration_ms: number;
};
type Done = {
  text: string;
  raw_text?: string;
  language: string;
  duration_ms: number;
  latency_ms: number;
  status?: string;
};
type Overlay = {
  visible: boolean;
  recording: boolean;
  level: number;
  preview: string;
  status: string;
};
const app = document.getElementById("app")!;
let settings: Settings,
  packs: Pack[] = [];
let view: View = "home",
  onboardStep = 0,
  setupLang = "auto",
  historyQuery = "",
  modelQuery = "";
let phase: "idle" | "starting" | "recording" | "processing" = "idle",
  micPreview = "",
  level = 0;
let result: Done | null = null,
  draft = "",
  hotkeyReady = false;
let message = "",
  messageError = false,
  activePack: string | null = null,
  starterRunning = false,
  busyAction = false;
const progress = new Map<
  string,
  { received: number; total: number; phase: string }
>();
const icons: Record<string, string> = {
  home: '<path d="M12 2a3 3 0 0 0-3 3v6a3 3 0 0 0 6 0V5a3 3 0 0 0-3-3z"/><path d="M5 10v1a7 7 0 0 0 14 0v-1M12 18v4m-4 0h8"/>',
  history:
    '<path d="M3 12a9 9 0 1 0 3-6.7L3 8m0-5v5h5"/><path d="M12 7v5l3 2"/>',
  dictionary:
    '<path d="M4 4h6a3 3 0 0 1 3 3v14a3 3 0 0 0-3-3H4zM20 4h-4a3 3 0 0 0-3 3v14a3 3 0 0 1 3-3h4z"/>',
  models:
    '<circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3a15 15 0 0 1 0 18M12 3a15 15 0 0 0 0 18"/>',
  settings:
    '<circle cx="12" cy="12" r="3"/><path d="M12 2v3m0 14v3M2 12h3m14 0h3M5 5l2 2m10 10 2 2M5 19l2-2M17 7l2-2"/>',
  shield:
    '<path d="m12 3 8 3v6c0 5-4 8-8 10-4-2-8-5-8-10V6z"/><path d="m8 12 3 3 5-6"/>',
  arrow: '<path d="M5 12h14m-6-6 6 6-6 6"/>',
  stop: '<rect x="6" y="6" width="12" height="12" rx="2"/>',
  check: '<path d="m5 12 4 4 10-10"/>',
  sun: '<circle cx="12" cy="12" r="4"/><path d="M12 2v3m0 14v3M2 12h3m14 0h3M5 5l2 2m10 10 2 2M5 19l2-2M17 7l2-2"/>',
};
const icon = (name: string, cls = "") =>
  `<svg class="${cls}" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${icons[name] || icons.home}</svg>`;
const escapeHtml = (s: unknown) =>
  String(s ?? "").replace(
    /[&<>"']/g,
    (c) =>
      ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[
        c
      ]!,
  );
const $ = (id: string) => document.getElementById(id);
const errorText = (e: unknown) => (e instanceof Error ? e.message : String(e));
const langLabel = (l: string) =>
  l === "auto"
    ? "Auto-detect"
    : l === "hi"
      ? "Hindi / Hinglish"
      : l === "en"
        ? "English"
        : LANGUAGES.find((x) => x[0] === l)?.[1] || l;
const active = () => phase !== "idle";
function ready(lang = settings.language) {
  const installed = packs.filter((p) => p.installed);
  return (
    installed.some((p) => p.id === "vad") &&
    installed.some(
      (p) =>
        p.kind === "asr" &&
        (lang === "auto" ||
          p.languages.includes(lang) ||
          (["nb", "nn"].includes(lang) && p.languages.includes("no"))),
    ) &&
    (lang !== "auto" || installed.some((p) => p.id === "lid"))
  );
}
function starterIds(lang = setupLang) {
  const ids = ["vad", "para"];
  if (lang === "auto") ids.push("lid");
  if (lang === "auto" || lang === "en") {
    ids.push(
      packs.find((p) => p.installed && p.languages.includes("en"))?.id ||
        "en-es-it-pt",
    );
  }
  if (lang === "auto" || lang === "hi") ids.push("hi-mr-ur");
  return [...new Set(ids)];
}
const setupReady = () =>
  starterIds().every((id) => packs.some((p) => p.id === id && p.installed));
function notify(text: string, error = false) {
  message = text;
  messageError = error;
  const el = $("notice");
  if (el) {
    el.textContent = text;
    el.className = "notice " + (error ? "error" : "ok");
    el.hidden = !text;
  }
}
function applyTheme() {
  const dark =
    settings.theme === "dark" ||
    (settings.theme === "system" &&
      matchMedia("(prefers-color-scheme: dark)").matches);
  const root = document.documentElement;
  const theme = dark ? "dark" : "light";
  if (root.dataset.theme === theme) return;
  // Apply the full palette atomically; interpolating foreground/background
  // colors independently creates a low-contrast flash midway through a switch.
  root.classList.add("theme-switch");
  root.dataset.theme = theme;
  requestAnimationFrame(() => requestAnimationFrame(() => root.classList.remove("theme-switch")));

}
async function refresh() {
  settings = await invoke<Settings>("get_settings");
  settings.history_enabled ??= true;
  packs = await invoke<Pack[]>("list_packs");
  hotkeyReady = await invoke<boolean>("hotkey_status").catch(() => false);
  applyTheme();
}
async function save(next: Settings) {
  await invoke("save_settings", { settings: next });
  settings = await invoke<Settings>("get_settings");
  settings.history_enabled ??= true;
  hotkeyReady = await invoke<boolean>("hotkey_status").catch(() => hotkeyReady);
  applyTheme();
}
function route(next: View) {
  if (view === next) return;
  const previousFocus = document.activeElement?.matches("[data-view]");
  view = next;
  message = "";
  render();
  $("main")?.scrollTo(0, 0);
  if (previousFocus) {
    document.querySelector<HTMLButtonElement>('[data-view="' + next + '"]')?.focus({preventScroll:true});
  }
  // Animate only an intentional page switch, never a mic/IPC state update.
  if (!matchMedia("(prefers-reduced-motion: reduce)").matches) {
    document.querySelector(".content")?.animate(
      [{opacity:.85,transform:"translateY(4px)"},{opacity:1,transform:"translateY(0)"}],
      {duration:190,easing:"cubic-bezier(.22,.75,.25,1)"}
    );
  }
}
const LANGUAGES: [string, string][] = [
  ["en", "English"],
  ["hi", "Hindi"],
  ["es", "Spanish"],
  ["it", "Italian"],
  ["pt", "Portuguese"],
  ["fr", "French"],
  ["de", "German"],
  ["ru", "Russian"],
  ["uk", "Ukrainian"],
  ["zh", "Chinese"],
  ["ja", "Japanese"],
  ["ko", "Korean"],
  ["ar", "Arabic"],
  ["bn", "Bengali"],
  ["id", "Indonesian"],
  ["ms", "Malay"],
  ["tr", "Turkish"],
  ["az", "Azerbaijani"],
  ["vi", "Vietnamese"],
  ["th", "Thai"],
  ["lo", "Lao"],
  ["pl", "Polish"],
  ["cs", "Czech"],
  ["sk", "Slovak"],
  ["nl", "Dutch"],
  ["sv", "Swedish"],
  ["no", "Norwegian"],
  ["nb", "Norwegian Bokmål"],
  ["nn", "Norwegian Nynorsk"],
  ["da", "Danish"],
  ["is", "Icelandic"],
  ["af", "Afrikaans"],
  ["gu", "Gujarati"],
  ["pa", "Punjabi"],
  ["si", "Sinhala"],
  ["or", "Odia"],
  ["as", "Assamese"],
  ["ta", "Tamil"],
  ["te", "Telugu"],
  ["kn", "Kannada"],
  ["ml", "Malayalam"],
  ["mr", "Marathi"],
  ["ur", "Urdu"],
  ["fa", "Persian"],
  ["km", "Khmer"],
  ["bg", "Bulgarian"],
  ["sr", "Serbian"],
  ["hr", "Croatian"],
  ["bs", "Bosnian"],
  ["sl", "Slovenian"],
  ["mk", "Macedonian"],
  ["hu", "Hungarian"],
  ["fi", "Finnish"],
  ["et", "Estonian"],
  ["ro", "Romanian"],
  ["sq", "Albanian"],
  ["el", "Greek"],
  ["he", "Hebrew"],
  ["uz", "Uzbek"],
  ["yue", "Cantonese"],
  ["am", "Amharic"],
  ["my", "Burmese"],
  ["ka", "Georgian"],
  ["hy", "Armenian"],
  ["kk", "Kazakh"],
  ["ky", "Kyrgyz"],
  ["lt", "Lithuanian"],
  ["lv", "Latvian"],
  ["ku", "Kurdish"],
  ["mn", "Mongolian"],
  ["be", "Belarusian"],
  ["tg", "Tajik"],
  ["tk", "Turkmen"],
  ["tt", "Tatar"],
  ["ba", "Bashkir"],
];

function languageOptions(selected: string, includeAuto: boolean) {
  const auto = includeAuto
    ? `<option value="auto" ${selected === "auto" ? "selected" : ""}>Auto-detect</option>`
    : "";
  return (
    auto +
    LANGUAGES.map(
      ([code, name]) =>
        `<option value="${code}" ${selected === code ? "selected" : ""}>${name}</option>`,
    ).join("")
  );
}

function render() {
  if (!settings.onboarding_done) {
    app.innerHTML = onboardingHtml();
    bindOnboarding();
    return;
  }
  app.innerHTML = `<div class="shell"><aside><div class="brand"><img src="/mark.svg" alt=""><div><strong>Veylopic Voice</strong><small>VOICE WORKSPACE</small><span class="version">0.2.4</span></div></div><div class="nav-label">WORKSPACE</div><nav aria-label="Workspace">${(["home", "history", "dictionary", "models", "settings"] as View[]).map((k) => `<button class="nav ${view === k ? "active" : ""}" data-view="${k}" aria-label="${{ home: "Dictate", history: "History", dictionary: "Dictionary", models: "Languages", settings: "Settings" }[k]}" ${view === k ? 'aria-current="page"' : ""}>${icon(k)}<span>${{ home: "Dictate", history: "History", dictionary: "Dictionary", models: "Languages", settings: "Settings" }[k]}</span>${view === k ? "<i></i>" : ""}</button>`).join("")}</nav><div class="sidebar-bottom"><div class="private-card">${icon("shield")}<div><b>Local speech</b><small>No audio uploads</small></div></div><div class="sync-label"><i class="dot ${settings.ai_rewrite ? "amber" : ""}"></i>${settings.ai_rewrite ? "Optional text rewrite on" : "Offline mode"}</div></div></aside><main id="main"><header class="topbar"><div><span class="crumb">WORKSPACE</span><span class="crumb-sep">/</span><b>${{ home: "Dictation", history: "History", dictionary: "Dictionary", models: "Languages", settings: "Settings" }[view]}</b></div><div class="top-actions"><span class="badge"><i class="dot ${ready() ? "" : "amber"}"></i>${ready() ? "Engine ready" : "Setup needed"}</span><button class="icon-btn" id="theme-btn" aria-label="Toggle light or dark mode">${icon("sun")}</button></div></header><div class="content"><div id="notice" role="status" class="notice ${messageError ? "error" : "ok"}" ${message ? "" : "hidden"}>${escapeHtml(message)}</div>${view === "home" ? homeHtml() : view === "history" ? historyHtml() : view === "dictionary" ? dictionaryHtml() : view === "models" ? modelsHtml() : settingsHtml()}</div></main></div>`;
  document
    .querySelectorAll<HTMLButtonElement>("[data-view]")
    .forEach((b) => (b.onclick = () => route(b.dataset.view as View)));
  $("theme-btn")?.addEventListener("click", () =>
    run(async () => {
      await save({
        ...settings,
        theme:
          document.documentElement.dataset.theme === "dark" ? "light" : "dark",
      });
      render();
    }),
  );
  if (view === "home") bindHome();
  if (view === "history") bindHistory();
  if (view === "dictionary") bindDictionary();
  if (view === "models") bindModels();
  if (view === "settings") bindSettings();
}
function head(k: string, title: string, desc: string) {
  return `<div class="pagehead"><div><span class="eyebrow">${k}</span><h1>${title}</h1><p>${desc}</p></div></div>`;
}
function homeHtml() {
  const r = ready(),
    status =
      phase === "recording"
        ? "Listening"
        : phase === "starting"
          ? "Starting microphone"
          : phase === "processing"
            ? "Transcribing"
            : r
              ? "Ready to dictate"
              : "Models required";
  return `${head("YOUR VOICE. YOUR WORDS.", "Speak naturally.", "Capture a thought, shape it into clear text, and keep moving.")}
  <div class="hero-strip"><div class="hero-info"><span class="badge hero-badge"><i class="dot ${r ? "" : "amber"}"></i>${r ? "Local TinyASR" : "Language setup needed"}</span><h2>Make room for your ideas.</h2><p>Press ${escapeHtml(settings.hotkey)} from another app to dictate. ${settings.insert_mode === "review" ? "Review the draft here before copying." : "Automatic input is on for this session."}</p></div><div class="hotkey-panel"><small>GLOBAL SHORTCUT</small><strong>${escapeHtml(settings.hotkey.replaceAll("Control", "Ctrl").replaceAll("+", " + "))}</strong><span class="${hotkeyReady ? "" : "warn"}">${hotkeyReady ? "Registered" : "Not registered · Settings"}</span></div></div>
  <div class="workspace-grid"><section class="card capture-card"><div class="card-top"><div><span class="eyebrow">01 / CAPTURE</span><h2>Voice input</h2></div><span class="badge" id="capture-status"><i class="dot ${r ? "" : "amber"}"></i>${status}</span></div>
    <div class="mic-stage ${phase === "recording" ? "recording" : ""}"><div class="wave-line" aria-hidden="true">${Array.from({ length: 21 }, (_, i) => `<i style="--i:${i};--h:${9 + ((i * 13) % 31)}px"></i>`).join("")}</div><button id="record-btn" class="mic-button" aria-label="${phase === "recording" ? "Stop recording" : "Start recording"}" ${phase === "starting" || phase === "processing" || !r ? "disabled" : ""}>${icon(phase === "recording" ? "stop" : "home")}</button><p id="mic-state">${phase === "recording" ? "Listening · click to finish" : phase === "processing" ? "Processing speech" : r ? "Click to start" : "Download a language pack first"}</p><p id="mic-preview" class="live-preview">${escapeHtml(micPreview)}</p></div>
    <div class="quick-langs" aria-label="Recognition language">${["en", "hi", "auto"].map((l) => `<button data-language="${l}" class="chip ${settings.language === l ? "selected" : ""}" ${active() ? "disabled" : ""}>${langLabel(l)}</button>`).join("")}</div>
    <div class="capture-footer"><span>${escapeHtml(settings.microphone || "System microphone")}</span>${phase === "recording" ? '<button id="cancel-btn" class="ghost danger">Cancel</button>' : !r ? '<button id="open-models" class="primary">Set up models</button>' : '<span class="muted">Local processing</span>'}</div></section>
  <section class="card transcript-card"><div class="card-top"><div><span class="eyebrow">02 / REFINE</span><h2>Transcript</h2></div><span class="badge">${result ? escapeHtml(langLabel(result.language)) : "New draft"}</span></div><label class="sr-only" for="transcript">Editable transcript</label><textarea id="transcript" placeholder="Your words will appear here. Edit before you copy or export." rows="7">${escapeHtml(draft)}</textarea><div class="text-meta"><span id="word-count">${draft.trim() ? draft.trim().split(/\s+/u).length : 0} words</span><span>${result ? escapeHtml(result.status || "Ready to review") + " · " + Math.round(result.latency_ms) + " ms processing" : "No text saved yet"}</span></div>
    <div class="transcript-actions"><button id="copy-result" class="primary" ${draft.trim() ? "" : "disabled"}>Copy text ${icon("arrow")}</button><button id="restore-result" class="ghost" ${result ? "" : "disabled"}>Restore</button><button id="clear-result" class="ghost">Clear</button></div><div class="export-row"><input id="export-path" aria-label="TXT output path" placeholder="Optional path · opens save dialog if blank"><button id="export-result" class="ghost" ${draft.trim() ? "" : "disabled"}>Export TXT</button></div></section></div>
  <div class="bottom-grid"><section class="card mini"><span class="eyebrow">TRY IT SAFELY</span><h3>Test dictation</h3><p>Bundled samples do not paste into another app.</p><div class="hero-actions">${["english", "hindi", "hinglish"].map((l) => `<button id="try-${l === "english" ? "en" : l === "hindi" ? "hi" : l}" class="ghost" data-sample="${l}" ${active() ? "disabled" : ""}>${l[0].toUpperCase() + l.slice(1)}</button>`).join("")}</div></section>
  <section class="card mini"><span class="eyebrow">AUDIO FILE</span><h3>Transcribe a WAV</h3><p>Up to 10 minutes, processed locally. No upload.</p><div class="inline file-control"><input id="wav-path" aria-label="WAV file path" placeholder="Choose WAV or paste path"><button id="wav-run" class="ghost" ${active() ? "disabled" : ""}>Transcribe</button></div></section><section class="card mini"><span class="eyebrow">YOUR PREFERENCES</span><h3>Cleanup preset</h3><p>Keep natural speech or remove fillers and format punctuation.</p><div class="hero-actions"><button class="chip ${settings.remove_fillers && settings.spoken_corrections && settings.format_rules ? "selected" : ""}" data-preset="clean">Clean</button><button class="chip ${!settings.remove_fillers && !settings.spoken_corrections && !settings.format_rules ? "selected" : ""}" data-preset="verbatim">Minimal</button></div></section></div>`;
}
async function run(fn: () => Promise<void>) {
  try {
    await fn();
  } catch (e) {
    notify(errorText(e), true);
  }
}
function acceptDone(done: Done | null) {
  phase = "idle";
  micPreview = "";
  if (done) {
    result = done;
    draft = done.text;
    notify(
      done.status || "Transcript ready",
      done.status?.includes("failed") || false,
    );
  } else notify("No speech detected.");
  if (view === "home") render();
}
function bindHome() {
  const box = $("transcript") as HTMLTextAreaElement;
  box.oninput = () => {
    draft = box.value;
    $("word-count")!.textContent =
      (draft.trim() ? draft.trim().split(/\s+/u).length : 0) + " words";
    for (const id of ["copy-result", "export-result"]) {
      ($(id) as HTMLButtonElement).disabled = !draft.trim();
    }
  };
  $("record-btn")?.addEventListener("click", () =>
    run(async () => {
      if (phase === "recording") {
        phase = "processing";
        render();
        try {
          acceptDone(
            await invoke<Done | null>("stop_dictation", { insert: false }),
          );
        } catch (e) {
          phase = "idle";
          render();
          throw e;
        }
      } else if (!active() && ready()) {
        phase = "starting";
        render();
        try {
          await invoke("start_dictation");
          phase = "recording";
          render();
        } catch (e) {
          phase = "idle";
          render();
          throw e;
        }
      }
    }),
  );
  $("cancel-btn")?.addEventListener("click", () =>
    run(async () => {
      await invoke("cancel_dictation");
      phase = "idle";
      micPreview = "";
      notify("Recording cancelled. Nothing saved.");
      render();
    }),
  );
  $("open-models")?.addEventListener("click", () => route("models"));
  document.querySelectorAll<HTMLButtonElement>("[data-language]").forEach(
    (b) =>
      (b.onclick = () =>
        run(async () => {
          await save({
            ...settings,
            language: b.dataset.language!,
            fallback_language: b.dataset.language === "hi" ? "hi" : "en",
          });
          render();
        })),
  );
  document.querySelectorAll<HTMLButtonElement>("[data-preset]").forEach(
    (b) =>
      (b.onclick = () =>
        run(async () => {
          const clean = b.dataset.preset === "clean";
          await save({
            ...settings,
            remove_fillers: clean,
            spoken_corrections: clean,
            format_rules: clean,
          });
          notify(clean ? "Clean preset active" : "Minimal cleanup active");
          render();
        })),
  );
  $("copy-result")?.addEventListener("click", () =>
    run(async () => {
      await invoke("copy_text", { text: draft });
      notify("Copied.");
    }),
  );
  $("restore-result")?.addEventListener("click", () => {
    if (result) {
      draft = result.text;
      render();
      notify("Original recognized transcript restored.");
    }
  });
  $("clear-result")?.addEventListener("click", () => {
    draft = "";
    render();
    notify("Draft cleared. History is unchanged.");
  });
  $("export-result")?.addEventListener("click", () =>
    run(async () => {
      let path = ($("export-path") as HTMLInputElement).value.trim();
      if (!path) {
        const selected = await chooseSaveFile({
          title: "Export transcript",
          defaultPath: "Veylopic-Voice-transcript.txt",
          filters: [{ name: "Text file", extensions: ["txt"] }],
        });
        if (!selected) return;
        path = selected;
      }
      await invoke("export_text", { path, text: draft });
      notify("Text file saved.");
    }),
  );
  document.querySelectorAll<HTMLButtonElement>("[data-sample]").forEach(
    (b) =>
      (b.onclick = () =>
        run(async () => {
          if (active()) return;
          const name = b.dataset.sample!,
            lang = name === "english" ? "en" : "hi";
          if (!ready(lang))
            throw Error(
              "Install the " +
                langLabel(lang) +
                " pack and voice detection first.",
            );
          phase = "processing";
          render();
          try {
            acceptDone(await invoke<Done>("dictate_sample", { name }));
          } catch (e) {
            phase = "idle";
            render();
            throw e;
          }
        })),
  );
  $("wav-run")?.addEventListener("click", () =>
    run(async () => {
      if (active()) return;
      let path = ($("wav-path") as HTMLInputElement).value.trim();
      if (!path) {
        const selected = await chooseFile({
          title: "Choose WAV audio",
          multiple: false,
          directory: false,
          filters: [{ name: "WAV audio", extensions: ["wav"] }],
        });
        if (!selected) return;
        path = selected;
      }
      if (!/\.wav$/i.test(path)) throw Error("Choose a .wav file");
      if (!ready()) throw Error("Install the selected language pack first");
      phase = "processing";
      render();
      try {
        acceptDone(await invoke<Done>("dictate_path", { path }));
      } catch (e) {
        phase = "idle";
        render();
        throw e;
      }
    }),
  );
}
function historyHtml() {
  return `${head("LOCAL STORAGE", "History", "Find, copy or remove transcripts saved on this device.")}<div class="toolbar"><input id="history-q" placeholder="Search transcripts" value="${escapeHtml(historyQuery)}"><button class="ghost" id="history-toggle">${settings.history_enabled ? "Pause history" : "Resume history"}</button><button class="ghost danger" id="history-clear">Clear all</button></div><p class="muted">${settings.history_enabled ? "New dictations are saved locally." : "History paused. Existing entries remain."}</p><div id="history-list" class="history-list">Loading…</div>`;
}
let historySequence = 0;
async function fillHistory() {
  const seq = ++historySequence;
  const list = $("history-list");
  if (!list) return;
  try {
    const items = await invoke<HistoryItem[]>("history_list", {
      query: historyQuery,
    });
    if (seq !== historySequence || !list.isConnected) return;
    list.innerHTML = items.length
      ? items
          .map(
            (i) =>
              `<article class="hist"><header><time>${escapeHtml(new Date(i.created_at).toLocaleString())}</time><span>${escapeHtml(langLabel(i.language))} · ${Math.round(i.duration_ms / 1000)}s</span></header><p>${escapeHtml(i.text)}</p><div><button data-copy-id="${escapeHtml(i.id)}" class="ghost">Copy</button><button data-open-id="${escapeHtml(i.id)}" class="ghost">Open draft</button><button data-del="${escapeHtml(i.id)}" class="ghost danger">Delete</button></div></article>`,
          )
          .join("")
      : '<div class="empty">No matching transcripts.</div>';
    list.querySelectorAll<HTMLButtonElement>("[data-copy-id]").forEach(
      (b) =>
        (b.onclick = () =>
          run(async () => {
            await invoke("copy_text", {
              text: items.find((i) => i.id === b.dataset.copyId)!.text,
            });
            notify("Copied.");
          })),
    );
    list.querySelectorAll<HTMLButtonElement>("[data-open-id]").forEach(
      (b) =>
        (b.onclick = () => {
          const i = items.find((x) => x.id === b.dataset.openId)!;
          draft = i.text;
          result = null;
          route("home");
        }),
    );
    list.querySelectorAll<HTMLButtonElement>("[data-del]").forEach(
      (b) =>
        (b.onclick = () =>
          run(async () => {
            if (confirm("Delete this saved transcript?")) {
              await invoke("history_delete", { id: b.dataset.del });
              void fillHistory();
            }
          })),
    );
  } catch (e) {
    if (list.isConnected) list.textContent = errorText(e);
  }
}
function bindHistory() {
  $("history-q")!.oninput = () => {
    historyQuery = ($("history-q") as HTMLInputElement).value;
    void fillHistory();
  };
  $("history-clear")!.onclick = () =>
    run(async () => {
      if (confirm("Permanently clear local transcript history?")) {
        await invoke("history_clear");
        await fillHistory();
        notify("History cleared.");
      }
    });
  $("history-toggle")!.onclick = () =>
    run(async () => {
      await save({ ...settings, history_enabled: !settings.history_enabled });
      render();
    });
  void fillHistory();
}
function dictionaryHtml() {
  return `${head("PERSONAL VOCABULARY", "Dictionary", "Teach recognition your names, projects and specialist vocabulary.")}<section class="card section-card"><h2>Custom words</h2><p class="muted">Bias speech recognition toward these terms.</p><form id="word-form" class="inline"><input id="word-in" maxlength="120" placeholder="e.g. Abhishek, Veylopic, Kubernetes"><button class="primary">Add word</button></form><ul class="plain">${settings.dictionary.map((w, i) => `<li><span>${escapeHtml(w)}</span><button class="ghost" data-del-word="${i}">Remove</button></li>`).join("") || '<li class="muted">No custom words yet.</li>'}</ul></section><section class="card section-card"><h2>Replacement phrases</h2><p class="muted">Replace repeated misrecognitions after transcription.</p><form id="rep-form" class="inline"><input id="rep-from" maxlength="120" placeholder="Heard as"><input id="rep-to" maxlength="240" placeholder="Write as"><button class="primary">Add rule</button></form><ul class="plain">${settings.replacements.map((r, i) => `<li><span>${escapeHtml(r.from)} → ${escapeHtml(r.to)}</span><button class="ghost" data-del-rep="${i}">Remove</button></li>`).join("") || '<li class="muted">No replacements yet.</li>'}</ul></section>`;
}
function bindDictionary() {
  $("word-form")!.onsubmit = (e) => {
    e.preventDefault();
    void run(async () => {
      const w = ($("word-in") as HTMLInputElement).value.trim();
      if (!w) return;
      if (settings.dictionary.some((x) => x.toLowerCase() === w.toLowerCase()))
        throw Error("This word already exists");
      await save({ ...settings, dictionary: [...settings.dictionary, w] });
      render();
    });
  };
  $("rep-form")!.onsubmit = (e) => {
    e.preventDefault();
    void run(async () => {
      const from = ($("rep-from") as HTMLInputElement).value.trim(),
        to = ($("rep-to") as HTMLInputElement).value.trim();
      if (!from || !to) throw Error("Enter both phrases");
      if (settings.replacements.some((r) => r.from === from))
        throw Error("A replacement for this phrase already exists");
      await save({
        ...settings,
        replacements: [...settings.replacements, { from, to }],
      });
      render();
    });
  };
  document.querySelectorAll<HTMLButtonElement>("[data-del-word]").forEach(
    (b) =>
      (b.onclick = () =>
        run(async () => {
          await save({
            ...settings,
            dictionary: settings.dictionary.filter(
              (_, i) => i !== Number(b.dataset.delWord),
            ),
          });
          render();
        })),
  );
  document.querySelectorAll<HTMLButtonElement>("[data-del-rep]").forEach(
    (b) =>
      (b.onclick = () =>
        run(async () => {
          await save({
            ...settings,
            replacements: settings.replacements.filter(
              (_, i) => i !== Number(b.dataset.delRep),
            ),
          });
          render();
        })),
  );
}
function packRow(p: Pack, setup = false) {
  const prog = progress.get(p.id),
    pct = prog?.total
      ? Math.min(100, Math.round((prog.received / prog.total) * 100))
      : p.installed
        ? 100
        : Math.round(((p.partial_bytes || 0) / Math.max(p.bytes, 1)) * 100),
    running = activePack === p.id;
  return `<article class="pack"><div class="pack-icon">${icon(p.kind === "asr" ? "models" : "settings")}</div><div class="pack-detail"><strong>${escapeHtml(p.label)}</strong><span>${escapeHtml(p.size_label)} · ${p.kind === "asr" ? escapeHtml(p.languages.join(" · ")) : escapeHtml(p.kind.toUpperCase())}</span><em data-progress="${escapeHtml(p.id)}">${p.installed ? "Installed" : running ? "Downloading…" : (p.partial_bytes || 0) > 0 ? "Partial · resume available" : "Not installed"}</em>${!p.installed ? `<progress data-bar="${escapeHtml(p.id)}" max="100" value="${pct}"></progress>` : ""}</div><div class="pack-actions">${running ? `<button class="ghost" data-pause="${escapeHtml(p.id)}">Pause</button>` : setup ? "" : p.installed ? `<button class="ghost danger" data-del-pack="${escapeHtml(p.id)}" ${activePack ? "disabled" : ""}>Remove</button>` : `<button class="primary" data-dl="${escapeHtml(p.id)}" ${activePack ? "disabled" : ""}>${p.partial_bytes ? "Resume" : "Download"}</button>`}</div></article>`;
}
function modelsHtml() {
  const installed = packs.filter((p) => p.installed).length;
  const mb =
    packs.filter((p) => p.installed).reduce((n, p) => n + p.bytes, 0) / 1e6;
  return `${head("ON-DEVICE ENGINE", "Languages", "Download only what you need. Every pack is checked against its pinned SHA-256.")}<div class="metrics"><div class="metric"><small>INSTALLED PACKS</small><strong>${installed}</strong></div><div class="metric"><small>COMPRESSED SIZE</small><strong>${mb.toFixed(1)} <span>MB</span></strong></div><div class="metric"><small>DOWNLOAD STATE</small><strong>${activePack ? "Active" : "Idle"}</strong></div></div><section class="card section-card"><h2>Import a downloaded model</h2><p class="muted">Extract a ZIP first, choose the matching pack, then paste the full .gz file path. Wrong or corrupted files are rejected.</p><div class="inline import-control"><select id="import-id">${packs.map((p) => `<option value="${escapeHtml(p.id)}">${escapeHtml(p.label)}</option>`).join("")}</select><input id="import-path" placeholder="Choose .gz or paste path" aria-label="Compressed model file path"><button id="import-run" class="ghost" ${activePack ? "disabled" : ""}>Import</button></div></section><div class="toolbar"><input id="models-q" placeholder="Search languages or model packs" value="${escapeHtml(modelQuery)}"></div><div class="packs" id="model-list">${
    filterPacks()
      .map((p) => packRow(p))
      .join("") || '<div class="empty">No matching packs.</div>'
  }</div>`;
}
function filterPacks() {
  return packs.filter((p) =>
    (p.label + " " + p.id + " " + p.languages.join(" "))
      .toLowerCase()
      .includes(modelQuery.toLowerCase()),
  );
}
async function loadPacks() {
  packs = await invoke<Pack[]>("list_packs");
}
async function download(id: string) {
  if (activePack) throw Error("A download is already active");
  activePack = id;
  render();
  try {
    await invoke("download_pack", { id });
    notify("Pack installed and verified.");
  } finally {
    activePack = null;
    await loadPacks();
    render();
  }
}
function bindPackActions() {
  document.querySelectorAll<HTMLButtonElement>("[data-pause]").forEach(
    (b) =>
      (b.onclick = () =>
        run(async () => {
          await invoke("pause_download", { id: b.dataset.pause });
          notify("Pausing download…");
        })),
  );
  document
    .querySelectorAll<HTMLButtonElement>("[data-dl]")
    .forEach((b) => (b.onclick = () => run(() => download(b.dataset.dl!))));
  document.querySelectorAll<HTMLButtonElement>("[data-del-pack]").forEach(
    (b) =>
      (b.onclick = () =>
        run(async () => {
          if (confirm("Remove this local model? You can download it later.")) {
            await invoke("delete_pack", { id: b.dataset.delPack });
            await loadPacks();
            render();
          }
        })),
  );
}
function bindModels() {
  $("models-q")!.oninput = () => {
    modelQuery = ($("models-q") as HTMLInputElement).value;
    $("model-list")!.innerHTML =
      filterPacks()
        .map((p) => packRow(p))
        .join("") || '<div class="empty">No matching packs.</div>';
    bindPackActions();
  };
  $("import-run")!.onclick = () =>
    run(async () => {
      if (activePack) return;
      const id = ($("import-id") as HTMLSelectElement).value;
      let path = ($("import-path") as HTMLInputElement).value.trim();
      if (!path) {
        const selected = await chooseFile({
          title: "Choose compressed model",
          multiple: false,
          directory: false,
          filters: [{ name: "Compressed model", extensions: ["gz"] }],
        });
        if (!selected) return;
        path = selected;
      }
      if (!/\.gz$/i.test(path))
        throw Error("Choose a compressed .gz model file");
      await invoke("import_pack", { id, path });
      await loadPacks();
      notify("Model imported and verified.");
      render();
    });
  bindPackActions();
}
function settingsHtml() {
  const check = (name: keyof Settings, title: string, desc: string) =>
    `<label class="check"><input type="checkbox" name="${name}" ${settings[name] ? "checked" : ""}><span><b>${title}</b><small>${desc}</small></span></label>`;
  return `${head("MAKE IT YOURS", "Settings", "Choose how Veylopic Voice listens, writes and stores your text.")}<form id="settings-form" class="settings"><section class="card section-card"><h2>Input & shortcut</h2><div class="form-grid"><label>Global hotkey <input name="hotkey" value="${escapeHtml(settings.hotkey)}"></label><label>Mode <select name="mode"><option value="hold" ${settings.mode === "hold" ? "selected" : ""}>Hold to talk</option><option value="toggle" ${settings.mode === "toggle" ? "selected" : ""}>Toggle</option></select></label><label>Microphone <select name="microphone" id="mic-select"><option value="">System default</option></select></label><label>Insertion <select name="insert_mode"><option value="review" ${settings.insert_mode === "review" ? "selected" : ""}>Review draft (recommended)</option><option value="type" ${settings.insert_mode === "type" ? "selected" : ""}>Auto-type (this session)</option><option value="paste" ${settings.insert_mode === "paste" ? "selected" : ""}>Auto-paste (this session)</option></select></label><label>Recognition language <select name="language">${languageOptions(settings.language, true)}</select></label><label>Auto fallback <select name="fallback_language">${languageOptions(settings.fallback_language, false)}</select></label></div><p class="muted">Review mode never sends keystrokes. Automatic input cannot verify the target field. Keep focus unchanged; avoid sensitive forms. Paste restores plain text only. Review mode resets at restart.</p><button type="button" id="probe" class="ghost">Test microphone</button></section><section class="card section-card"><h2>Cleanup & privacy</h2>${check("remove_fillers", "Remove fillers", "Remove common hesitation words.")}${check("spoken_corrections", "Spoken corrections", "Apply recognized corrections.")}${check("format_rules", "Formatting", "Apply local punctuation and formatting rules.")}${check("history_enabled", "Local history", "Save raw and cleaned text on this device.")}${check("launch_at_login", "Launch at login", "Optional background startup.")}<label>Appearance <select name="theme"><option value="system" ${settings.theme === "system" ? "selected" : ""}>System</option><option value="light" ${settings.theme === "light" ? "selected" : ""}>Light</option><option value="dark" ${settings.theme === "dark" ? "selected" : ""}>Dark</option></select></label></section><section class="card section-card"><div class="card-top"><h2>Optional cloud rewrite</h2><span class="badge"><i class="dot ${settings.ai_rewrite ? "amber" : ""}"></i>${settings.ai_rewrite ? "Enabled for this session" : "Disabled"}</span></div><p class="muted">Speech recognition always stays local. If enabled, finished microphone text goes to your chosen endpoint. API charges may apply. Keys exist only in memory until exit; they are not stored on disk.</p>${check("ai_rewrite", "Enable text rewrite for this session", "Requires your own key. Samples and WAV files remain local.")}<div class="form-grid"><label>Base endpoint <input name="ai_endpoint" value="${escapeHtml(settings.ai_endpoint)}"></label><label>Model <input name="ai_model" value="${escapeHtml(settings.ai_model)}"></label><label>API key <input name="ai_key" type="password" autocomplete="off" placeholder="${settings.ai_key_set ? "Session key set · leave blank to keep" : "Not stored"}"></label><label>Tone<select name="ai_tone">${["casual", "professional", "concise"].map((t) => `<option value="${t}" ${settings.ai_tone === t ? "selected" : ""}>${t}</option>`).join("")}</select></label></div></section><div class="save-bar"><button class="primary" type="submit">Save settings</button><span id="save-status" class="muted"></span></div></form>`;
}
function bindSettings() {
  void run(async () => {
    const list = await invoke<string[]>("list_microphones"),
      sel = $("mic-select") as HTMLSelectElement | null;
    if (!sel) return;
    for (const m of list) {
      const o = document.createElement("option");
      o.value = m;
      o.textContent = m;
      o.selected = settings.microphone === m;
      sel.append(o);
    }
  });
  $("probe")!.onclick = () =>
    run(async () =>
      notify(
        await invoke<string>("probe_microphone", {
          microphone: ($("mic-select") as HTMLSelectElement).value || null,
        }),
      ),
    );
  ($("settings-form") as HTMLFormElement).onsubmit = (e) => {
    e.preventDefault();
    void run(async () => {
      const f = new FormData(e.target as HTMLFormElement);
      const val = (k: string) => String(f.get(k) || "");
      const next: Settings = {
        ...settings,
        hotkey: val("hotkey").trim(),
        mode: val("mode") as Mode,
        microphone: val("microphone") || null,
        language: val("language"),
        fallback_language: val("fallback_language"),
        theme: val("theme"),
        insert_mode: val("insert_mode"),
        remove_fillers: f.has("remove_fillers"),
        spoken_corrections: f.has("spoken_corrections"),
        format_rules: f.has("format_rules"),
        history_enabled: f.has("history_enabled"),
        launch_at_login: f.has("launch_at_login"),
        ai_rewrite: f.has("ai_rewrite"),
        ai_endpoint: val("ai_endpoint").trim(),
        ai_model: val("ai_model").trim(),
        ai_key: val("ai_key"),
        ai_tone: val("ai_tone"),
      };
      if (next.insert_mode !== "review" && next.insert_mode !== settings.insert_mode &&
        !confirm("Enable automatic input for this session? Text goes to whichever field is focused when processing finishes. Keep focus unchanged; never use in sensitive forms. Cancel to keep review mode.")) return;
      if (
        next.ai_rewrite &&
        (!settings.ai_rewrite || next.ai_endpoint !== settings.ai_endpoint) &&
        !confirm(
          "Enable text rewrite? Finished microphone text will be sent to this endpoint and your API account may be charged.",
        )
      )
        return;
      await save(next);
      render();
      notify("Settings saved");
      $("save-status")!.textContent = "Saved";
    });
  };
}
function onboardingHtml() {
  const titles = [
    "Welcome to your voice workspace",
    "Check your microphone",
    "Choose your language",
    "Install the required packs",
    "Try Veylopic Voice",
  ];
  return `<div class="onboard"><div class="ob-brand"><img src="/mark.svg" alt=""><strong>Veylopic Voice <span>0.2.4</span></strong></div><section class="card ob-card"><div class="steps">${titles.map((_, i) => `<i class="${i <= onboardStep ? "on" : ""}"></i>`).join("")}</div><span class="eyebrow">STEP ${onboardStep + 1} / 5</span><h1>${titles[onboardStep]}</h1><div id="notice" role="status" class="notice ${messageError ? "error" : "ok"}" ${message ? "" : "hidden"}>${escapeHtml(message)}</div>${
    onboardStep === 0
      ? "<p>Speak, transcribe on your device, and review your words before you share. No account or paid API required.</p>"
      : onboardStep === 1
        ? `<p>Check the device only when you choose. On macOS, accessibility is needed for typing into other apps.</p><div class="hero-actions"><button id="ob-mic" class="primary">Check microphone</button><button id="ob-ax" class="ghost">Accessibility info</button></div><p id="ob-mic-status" class="muted"></p>`
        : onboardStep === 2
          ? `<p>Start with a pack that matches your speech. Auto-detect downloads both English and Hindi and the language ID model.</p><label>Recognition language<select id="ob-lang"><option value="auto" ${setupLang === "auto" ? "selected" : ""}>Auto-detect · English + Hindi</option><option value="en" ${setupLang === "en" ? "selected" : ""}>English</option><option value="hi" ${setupLang === "hi" ? "selected" : ""}>Hindi / Hinglish</option></select></label>`
          : onboardStep === 3
            ? `<p>${
                (starterIds()
                  .map((id) => packs.find((p) => p.id === id))
                  .filter(Boolean)
                  .reduce((n, p) => n + (p!.installed ? 0 : p!.bytes), 0) /
                  1e6) |
                0
              } MB left to download (compressed). Nothing downloads before you press the button.</p><div class="packs">${packs
                .filter((p) => starterIds().includes(p.id))
                .map((p) => packRow(p, true))
                .join(
                  "",
                )}</div><button class="primary" id="ob-download" ${starterRunning || setupReady() ? "disabled" : ""}>${setupReady() ? "Packs installed" : starterRunning ? "Downloading…" : "Download required packs"}</button>`
            : `<p>Play a bundled sample. It stays local and never pastes into another app.</p><textarea id="ob-try" rows="4" placeholder="Sample transcript appears here">${escapeHtml(draft)}</textarea><button id="ob-sample" class="ghost">Transcribe ${setupLang === "hi" ? "Hindi" : "English"} sample</button>`
  }<div class="ob-nav">${onboardStep > 0 ? '<button class="ghost" id="ob-back" ' + (starterRunning ? "disabled" : "") + ">Back</button>" : "<span></span>"}<button class="primary" id="ob-next" ${onboardStep === 3 && (!setupReady() || starterRunning) ? "disabled" : ""}>${onboardStep === 4 ? "Start using Veylopic Voice" : "Continue"} ${icon("arrow")}</button></div></section><span class="muted">Your audio never leaves your device.</span></div>`;
}
async function downloadStarter() {
  if (starterRunning || activePack) return;
  starterRunning = true;
  message = "";
  render();
  try {
    for (const id of starterIds()) {
      if (packs.find((p) => p.id === id)?.installed) continue;
      activePack = id;
      render();
      await invoke("download_pack", { id });
      await loadPacks();
      activePack = null;
    }
    notify("Required packs verified.");
  } catch (e) {
    notify(errorText(e), true);
  } finally {
    activePack = null;
    starterRunning = false;
    await loadPacks();
    render();
  }
}
function bindOnboarding() {
  $("ob-back")?.addEventListener("click", () => {
    if (starterRunning) return;
    onboardStep = Math.max(0, onboardStep - 1);
    message = "";
    render();
  });
  $("ob-next")!.onclick = () =>
    run(async () => {
      if (starterRunning || busyAction) return;
      busyAction = true;
      try {
        if (onboardStep === 2) {
          setupLang = ($("ob-lang") as HTMLSelectElement).value;
          await save({
            ...settings,
            language: setupLang,
            fallback_language: setupLang === "hi" ? "hi" : "en",
          });
        }
        if (onboardStep === 3 && !setupReady())
          throw Error("Download required packs first");
        if (onboardStep === 4) {
          await invoke("complete_onboarding");
          await refresh();
          draft = "";
          render();
          return;
        }
        onboardStep++;
        message = "";
        render();
      } finally {
        busyAction = false;
      }
    });
  $("ob-mic")?.addEventListener("click", () =>
    run(async () => {
      $("ob-mic-status")!.textContent = await invoke("probe_microphone", {
        microphone: settings.microphone,
      });
    }),
  );
  $("ob-ax")?.addEventListener("click", () =>
    run(async () => {
      const p = await invoke<{ os: string }>("platform_info");
      if (p.os === "macos") {
        await invoke("open_privacy_settings", { kind: "accessibility" });
        notify("Grant Accessibility to enable typing.");
      } else notify("Accessibility is only needed on macOS.");
    }),
  );
  $("ob-download")?.addEventListener("click", () => void downloadStarter());
  $("ob-sample")?.addEventListener("click", () =>
    run(async () => {
      if (busyAction) return;
      busyAction = true;
      try {
        const done = await invoke<Done>("dictate_sample", {
          name: setupLang === "hi" ? "hindi" : "english",
        });
        draft = done.text;
        ($("ob-try") as HTMLTextAreaElement).value = draft;
      } finally {
        busyAction = false;
      }
    }),
  );
  bindPackActions();
}
async function boot() {
  await refresh();
  setupLang = ["auto", "en", "hi"].includes(settings.language)
    ? settings.language
    : "auto";
  render();
  await listen<Done>("dictation-done", (e) => {
    if (settings.onboarding_done) acceptDone(e.payload);
  });
  await listen<string>("dictation-error", (e) => {
    phase = "idle";
    micPreview = "";
    notify(e.payload, true);
    render();
  });
  await listen("dictation-cancelled", () => {
    phase = "idle";
    micPreview = "";
    render();
  });
  await listen("history-changed", () => {
    if (view === "history") void fillHistory();
  });
  await listen<Overlay>("overlay", (e) => {
    const s = e.payload;
    if (s.recording) {
      phase = "recording";
      micPreview = s.preview || "";
      if (view === "home" && settings.onboarding_done) {
        const preview = $("mic-preview");
        if (preview) preview.textContent = micPreview;
        if (!$("cancel-btn")) render();
      }
    } else if (s.visible && s.status === "Transcribing") {
      phase = "processing";
      if (view === "home" && settings.onboarding_done) render();
    }
  });
  await listen<number>("overlay-level", (e) => {
    level = Math.min(1, Math.max(0, e.payload));
    document
      .querySelectorAll<HTMLElement>(".wave-line i")
      .forEach(
        (bar, i) =>
          (bar.style.height = 6 + level * (14 + ((i * 13) % 30)) + "px"),
      );
  });
  await listen<{ id: string; received: number; total: number; phase: string }>(
    "download-progress",
    (e) => {
      const x = e.payload;
      progress.set(x.id, x);
      const pct = x.total
        ? Math.min(100, Math.round((x.received / x.total) * 100))
        : 0;
      const label = document.querySelector<HTMLElement>(
        `[data-progress="${CSS.escape(x.id)}"]`,
      );
      if (label)
        label.textContent =
          x.phase === "ready" ? "Verified install" : `${x.phase} · ${pct}%`;
      const bar = document.querySelector<HTMLProgressElement>(
        `[data-bar="${CSS.escape(x.id)}"]`,
      );
      if (bar) bar.value = pct;
    },
  );
  window.addEventListener("keydown", (e) => {
    if (e.key === "Escape" && phase === "recording")
      void run(async () => {
        await invoke("cancel_dictation");
        phase = "idle";
        render();
        notify("Cancelled.");
      });
  });
  matchMedia("(prefers-color-scheme: dark)").addEventListener(
    "change",
    applyTheme,
  );
  // The real native desktop smoke test waits for this IPC round trip only
  // after settings, packs, rendering and event subscriptions have succeeded.
  await invoke("startup_ready");
  app.dataset.startupReady = "true";
}
boot().catch((e) => {
  app.innerHTML = '<main class="startup-failure"><section class="card"><h1>Veylopic Voice couldn’t start</h1><p>The desktop connection is not ready. Please retry or restart Veylopic Voice.</p><p id="startup-detail" role="alert"></p><button class="primary" id="startup-retry">Retry</button></section></main>';
  $("startup-detail")!.textContent = errorText(e);
  $("startup-retry")!.addEventListener("click", () => location.reload());
});
