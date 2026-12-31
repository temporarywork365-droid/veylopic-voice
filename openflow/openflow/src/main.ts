import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import "./styles.css";

type Mode = "hold" | "toggle";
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
  ai_tone: string;
  launch_at_login: boolean;
  onboarding_done: boolean;
  insert_mode: string;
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
};

type HistoryItem = {
  id: string;
  created_at: string;
  text: string;
  raw_text: string;
  language: string;
  duration_ms: number;
};

const app = document.getElementById("app")!;
let settings: Settings;
let packs: Pack[] = [];
let view: "home" | "history" | "dictionary" | "models" | "settings" = "home";
let historyQuery = "";
let onboardStep = 0;
let lastResult = "";

const LANGUAGES: [string, string][] = [
  ["en", "English"], ["hi", "Hindi"], ["es", "Spanish"], ["it", "Italian"], ["pt", "Portuguese"],
  ["fr", "French"], ["de", "German"], ["ru", "Russian"], ["uk", "Ukrainian"], ["zh", "Chinese"],
  ["ja", "Japanese"], ["ko", "Korean"], ["ar", "Arabic"], ["bn", "Bengali"], ["id", "Indonesian"],
  ["ms", "Malay"], ["tr", "Turkish"], ["az", "Azerbaijani"], ["vi", "Vietnamese"], ["th", "Thai"],
  ["lo", "Lao"], ["pl", "Polish"], ["cs", "Czech"], ["sk", "Slovak"], ["nl", "Dutch"],
  ["sv", "Swedish"], ["no", "Norwegian"], ["nb", "Norwegian Bokmål"], ["nn", "Norwegian Nynorsk"],
  ["da", "Danish"], ["is", "Icelandic"], ["af", "Afrikaans"],
  ["gu", "Gujarati"], ["pa", "Punjabi"], ["si", "Sinhala"], ["or", "Odia"], ["as", "Assamese"],
  ["ta", "Tamil"], ["te", "Telugu"], ["kn", "Kannada"], ["ml", "Malayalam"], ["mr", "Marathi"],
  ["ur", "Urdu"], ["fa", "Persian"], ["km", "Khmer"], ["bg", "Bulgarian"], ["sr", "Serbian"],
  ["hr", "Croatian"], ["bs", "Bosnian"], ["sl", "Slovenian"], ["mk", "Macedonian"], ["hu", "Hungarian"],
  ["fi", "Finnish"], ["et", "Estonian"], ["ro", "Romanian"], ["sq", "Albanian"], ["el", "Greek"],
  ["he", "Hebrew"], ["uz", "Uzbek"], ["yue", "Cantonese"], ["am", "Amharic"], ["my", "Burmese"],
  ["ka", "Georgian"], ["hy", "Armenian"], ["kk", "Kazakh"], ["ky", "Kyrgyz"], ["lt", "Lithuanian"],
  ["lv", "Latvian"], ["ku", "Kurdish"], ["mn", "Mongolian"], ["be", "Belarusian"], ["tg", "Tajik"],
  ["tk", "Turkmen"], ["tt", "Tatar"], ["ba", "Bashkir"],
];

function languageOptions(selected: string, includeAuto: boolean) {
  const auto = includeAuto
    ? `<option value="auto" ${selected === "auto" ? "selected" : ""}>Auto-detect</option>`
    : "";
  return auto + LANGUAGES.map(([code, name]) =>
    `<option value="${code}" ${selected === code ? "selected" : ""}>${name}</option>`,
  ).join("");
}

async function boot() {
  settings = await invoke<Settings>("get_settings");
  packs = await invoke<Pack[]>("list_packs");
  applyTheme(settings.theme);
  render();
  listen("history-changed", () => {
    if (view === "history") render();
  });
  listen<{ text: string }>("dictation-done", (e) => {
    lastResult = e.payload.text;
    if (view === "home") render();
  });
  listen<{ id: string; received: number; total: number; phase: string }>("download-progress", (e) => {
    const el = document.querySelector(`[data-progress="${e.payload.id}"]`) as HTMLElement | null;
    if (!el) return;
    const pct = e.payload.total ? Math.round((e.payload.received / e.payload.total) * 100) : 0;
    el.textContent = e.payload.phase === "ready" ? "Installed" : `${e.payload.phase} ${pct}%`;
  });
}

function applyTheme(theme: string) {
  const dark = theme === "dark" || (theme === "system" && window.matchMedia("(prefers-color-scheme: dark)").matches);
  document.documentElement.dataset.theme = dark ? "dark" : "light";
}

function render() {
  if (!settings.onboarding_done) {
    app.innerHTML = onboardingHtml();
    bindOnboarding();
    return;
  }
  app.innerHTML = `
    <div class="shell">
      <aside>
        <div class="brand">
          <img src="/icon.png" alt="" />
          <div>
            <strong>OpenFlow</strong>
            <span>Offline dictation</span>
          </div>
        </div>
        <nav>
          ${navBtn("home", "Dictate")}
          ${navBtn("history", "History")}
          ${navBtn("dictionary", "Dictionary")}
          ${navBtn("models", "Languages")}
          ${navBtn("settings", "Settings")}
        </nav>
        <p class="privacy">Audio stays on this laptop.</p>
      </aside>
      <main>${viewHtml()}</main>
    </div>`;
  bindShell();
}

function navBtn(id: typeof view, label: string) {
  return `<button class="nav ${view === id ? "active" : ""}" data-view="${id}">${label}</button>`;
}

function viewHtml() {
  if (view === "history") return historyHtml();
  if (view === "dictionary") return dictionaryHtml();
  if (view === "models") return modelsHtml();
  if (view === "settings") return settingsHtml();
  return homeHtml();
}

function homeHtml() {
  const ready = packs.some((p) => p.kind === "asr" && p.installed);
  return `
    <header class="pagehead">
      <h1>Speak, then keep writing</h1>
      <p>Hold <kbd>${escapeHtml(settings.hotkey)}</kbd> and talk. OpenFlow types the cleaned text into the app under your cursor.</p>
    </header>
    <section class="hero-card">
      <div>
        <div class="eyebrow">${settings.mode === "hold" ? "Push to talk" : "Toggle"} · ${settings.language === "auto" ? "Auto language" : settings.language}</div>
        <h2>${ready ? "Ready when you are" : "Download a language pack to begin"}</h2>
        <p>Streaming preview appears in a small pill. The accurate second pass lands at the cursor.</p>
      </div>
      <div class="hero-actions">
        <button class="primary" id="try-en">Try English sample</button>
        <button class="ghost" id="try-hi">Try Hindi sample</button>
        <button class="ghost" id="try-hinglish">Try Hinglish sample</button>
      </div>
    </section>
    ${lastResult ? `<section class="result"><span>Last dictation</span><p>${escapeHtml(lastResult)}</p></section>` : ""}
    <section class="tips">
      <article><h3>Private by design</h3><p>TinyASR runs on this CPU. Nothing is uploaded.</p></article>
      <article><h3>Works anywhere</h3><p>Mail, chat, docs, editors — wherever the caret is.</p></article>
      <article><h3>Your words</h3><p>Add names to the dictionary so rare terms stay intact.</p></article>
    </section>`;
}

function historyHtml() {
  return `
    <header class="pagehead">
      <h1>History</h1>
      <p>Recent dictations stay on this computer.</p>
    </header>
    <div class="toolbar">
      <input id="history-q" placeholder="Search dictations" value="${escapeHtml(historyQuery)}" />
      <button class="ghost" id="history-clear">Clear all</button>
    </div>
    <div id="history-list" class="history-list">Loading…</div>`;
}

function dictionaryHtml() {
  const words = settings.dictionary.map((w, i) => `<li><span>${escapeHtml(w)}</span><button data-del-word="${i}">Remove</button></li>`).join("");
  const reps = settings.replacements
    .map((r, i) => `<li><span>${escapeHtml(r.from)} → ${escapeHtml(r.to)}</span><button data-del-rep="${i}">Remove</button></li>`)
    .join("");
  return `
    <header class="pagehead">
      <h1>Dictionary</h1>
      <p>Bias recognition toward names and jargon, and replace phrases after transcription.</p>
    </header>
    <section class="card">
      <h2>Custom words</h2>
      <form id="word-form" class="inline"><input id="word-in" placeholder="OpenFlow, Priya, Kubernetes" /><button class="primary">Add</button></form>
      <ul class="plain">${words || "<li class='muted'>No custom words yet.</li>"}</ul>
    </section>
    <section class="card">
      <h2>Replacements</h2>
      <form id="rep-form" class="inline"><input id="rep-from" placeholder="heard as" /><input id="rep-to" placeholder="write as" /><button class="primary">Add</button></form>
      <ul class="plain">${reps || "<li class='muted'>No replacements yet.</li>"}</ul>
    </section>`;
}

function modelsHtml() {
  const rows = packs
    .map((p) => {
      const action = p.installed
        ? `<button class="ghost" data-del-pack="${p.id}">Remove</button>`
        : `<button class="primary" data-dl="${p.id}">Download</button>`;
      return `<article class="pack">
        <div>
          <strong>${escapeHtml(p.label)}</strong>
          <span>${escapeHtml(p.size_label)} · ${p.languages.join(", ") || p.kind}</span>
          <em data-progress="${p.id}">${p.installed ? "Installed" : "Not installed"}</em>
        </div>
        ${action}
      </article>`;
    })
    .join("");
  return `
    <header class="pagehead">
      <h1>Language packs</h1>
      <p>Each TinyASR pack is about 30–38 MB and is checked with SHA-256 after download.</p>
    </header>
    <div class="packs">${rows}</div>`;
}

function settingsHtml() {
  return `
    <header class="pagehead">
      <h1>Settings</h1>
      <p>Hotkey, microphone, cleanup, and optional rewrite.</p>
    </header>
    <form id="settings-form" class="settings">
      <label>Hotkey <input name="hotkey" value="${escapeHtml(settings.hotkey)}" /></label>
      <label>Mode
        <select name="mode">
          <option value="hold" ${settings.mode === "hold" ? "selected" : ""}>Hold to talk</option>
          <option value="toggle" ${settings.mode === "toggle" ? "selected" : ""}>Toggle</option>
        </select>
      </label>
      <label>Microphone <select name="microphone" id="mic-select"><option value="">System default</option></select></label>
      <label>Language
        <select name="language">${languageOptions(settings.language, true)}</select>
      </label>
      <label>Fallback language
        <select name="fallback_language">${languageOptions(settings.fallback_language, false)}</select>
      </label>
      <label>Theme
        <select name="theme">
          <option value="system" ${settings.theme === "system" ? "selected" : ""}>System</option>
          <option value="light" ${settings.theme === "light" ? "selected" : ""}>Light</option>
          <option value="dark" ${settings.theme === "dark" ? "selected" : ""}>Dark</option>
        </select>
      </label>
      <label>Insert method
        <select name="insert_mode">
          <option value="paste" ${settings.insert_mode === "paste" ? "selected" : ""}>Paste and restore clipboard</option>
          <option value="type" ${settings.insert_mode === "type" ? "selected" : ""}>Type characters</option>
        </select>
      </label>
      <label class="check"><input type="checkbox" name="remove_fillers" ${settings.remove_fillers ? "checked" : ""}/> Remove filler words</label>
      <label class="check"><input type="checkbox" name="spoken_corrections" ${settings.spoken_corrections ? "checked" : ""}/> Apply spoken corrections</label>
      <label class="check"><input type="checkbox" name="format_rules" ${settings.format_rules ? "checked" : ""}/> Rule-based formatting</label>
      <label class="check"><input type="checkbox" name="launch_at_login" ${settings.launch_at_login ? "checked" : ""}/> Launch at login</label>
      <fieldset>
        <legend>Optional AI rewrite</legend>
        <p class="muted">Off unless you add your own OpenAI-compatible key. Audio is never sent; only the finished text is.</p>
        <label class="check"><input type="checkbox" name="ai_rewrite" ${settings.ai_rewrite ? "checked" : ""}/> Enable rewrite</label>
        <label>Endpoint <input name="ai_endpoint" value="${escapeHtml(settings.ai_endpoint)}" /></label>
        <label>Model <input name="ai_model" value="${escapeHtml(settings.ai_model)}" /></label>
        <label>API key <input name="ai_key" type="password" value="${escapeHtml(settings.ai_key)}" /></label>
        <label>Tone
          <select name="ai_tone">
            <option value="casual" ${settings.ai_tone === "casual" ? "selected" : ""}>Casual</option>
            <option value="professional" ${settings.ai_tone === "professional" ? "selected" : ""}>Professional</option>
            <option value="concise" ${settings.ai_tone === "concise" ? "selected" : ""}>Concise</option>
          </select>
        </label>
      </fieldset>
      <button class="primary" type="submit">Save settings</button>
      <span id="save-status" class="muted"></span>
    </form>`;
}

function onboardingHtml() {
  const steps = [
    `<h1>Welcome to OpenFlow</h1><p>Hold a key, speak, and clean text appears where you are typing. Speech is recognized on this laptop.</p>`,
    `<h1>Microphone</h1><p>OpenFlow needs the microphone only while you dictate. On macOS, also allow Accessibility so text can be pasted into other apps.</p>
      <div class="hero-actions">
        <button class="primary" id="ob-mic">Check microphone</button>
        <button class="ghost" id="ob-ax">Open Accessibility settings</button>
      </div>
      <p id="ob-mic-status" class="muted"></p>`,
    `<h1>Choose a language</h1>
      <label>Language
        <select id="ob-lang">
          <option value="auto">Auto-detect</option>
          <option value="en">English</option>
          <option value="hi">Hindi</option>
        </select>
      </label>
      <p class="muted">English and Hindi packs download next, with progress and checksums. Shared voice models are about 6 MB.</p>`,
    `<h1>Download packs</h1><div id="ob-dl" class="packs"></div>`,
    `<h1>Try a dictation</h1><p>Use the sample, or hold ${escapeHtml(settings.hotkey)} and speak. The result is inserted into the box below.</p>
      <textarea id="ob-try" rows="4" placeholder="Dictation lands here if this window is focused."></textarea>
      <div class="hero-actions"><button class="primary" id="ob-sample">Dictate English sample</button></div>
      <p id="ob-out" class="muted"></p>`,
  ];
  return `
    <div class="onboard">
      <img src="/icon.png" alt="" class="ob-icon" />
      <div class="ob-card">
        <div class="steps">${steps.map((_, i) => `<i class="${i === onboardStep ? "on" : ""}"></i>`).join("")}</div>
        ${steps[onboardStep]}
        <div class="ob-nav">
          ${onboardStep > 0 ? `<button class="ghost" id="ob-back">Back</button>` : `<span></span>`}
          <button class="primary" id="ob-next">${onboardStep === steps.length - 1 ? "Start using OpenFlow" : "Continue"}</button>
        </div>
      </div>
    </div>`;
}

function bindShell() {
  document.querySelectorAll<HTMLButtonElement>("[data-view]").forEach((btn) => {
    btn.onclick = () => {
      view = btn.dataset.view as typeof view;
      render();
    };
  });
  document.getElementById("try-en")?.addEventListener("click", () => runSample("english"));
  document.getElementById("try-hi")?.addEventListener("click", () => runSample("hindi"));
  document.getElementById("try-hinglish")?.addEventListener("click", () => runSample("hinglish"));
  if (view === "history") {
    bindHistoryChrome();
    void fillHistory();
  }
  if (view === "settings") void fillMics();
  if (view === "models") bindModels();
  if (view === "dictionary") bindDictionary();
  document.getElementById("settings-form")?.addEventListener("submit", onSaveSettings);
}

async function runSample(name: string) {
  try {
    const done = await invoke<{ text: string }>("dictate_sample", { name });
    lastResult = done.text;
    render();
  } catch (err) {
    alert(String(err));
  }
}

function bindHistoryChrome() {
  const input = document.getElementById("history-q") as HTMLInputElement | null;
  input?.addEventListener("input", () => {
    historyQuery = input.value;
    void fillHistory();
  });
  document.getElementById("history-clear")?.addEventListener("click", async () => {
    await invoke("history_clear");
    void fillHistory();
  });
}

async function fillHistory() {
  const list = document.getElementById("history-list");
  if (!list) return;
  const items = await invoke<HistoryItem[]>("history_list", { query: historyQuery });
  if (!items.length) {
    list.innerHTML = `<p class="muted">No dictations yet.</p>`;
    return;
  }
  list.innerHTML = items
    .map(
      (it) => `<article class="hist">
        <header><time>${new Date(it.created_at).toLocaleString()}</time><span>${escapeHtml(it.language)}</span></header>
        <p>${escapeHtml(it.text)}</p>
        <div>
          <button data-copy-id="${it.id}">Copy</button>
          <button data-del="${it.id}">Delete</button>
        </div>
      </article>`,
    )
    .join("");
  list.querySelectorAll<HTMLButtonElement>("[data-copy-id]").forEach((b) => {
    b.onclick = () => {
      const item = items.find((it) => it.id === b.dataset.copyId);
      if (item) void invoke("copy_text", { text: item.text });
    };
  });
  list.querySelectorAll<HTMLButtonElement>("[data-del]").forEach((b) => {
    b.onclick = async () => {
      await invoke("history_delete", { id: b.dataset.del });
      void fillHistory();
    };
  });
}

async function fillMics() {
  const sel = document.getElementById("mic-select") as HTMLSelectElement | null;
  if (!sel) return;
  const mics = await invoke<string[]>("list_microphones");
  for (const m of mics) {
    const opt = document.createElement("option");
    opt.value = m;
    opt.textContent = m;
    if (settings.microphone === m) opt.selected = true;
    sel.appendChild(opt);
  }
}

function bindModels() {
  document.querySelectorAll<HTMLButtonElement>("[data-dl]").forEach((b) => {
    b.onclick = async () => {
      b.disabled = true;
      try {
        await invoke("download_pack", { id: b.dataset.dl });
        packs = await invoke<Pack[]>("list_packs");
        render();
      } catch (err) {
        alert(String(err));
        b.disabled = false;
      }
    };
  });
  document.querySelectorAll<HTMLButtonElement>("[data-del-pack]").forEach((b) => {
    b.onclick = async () => {
      await invoke("delete_pack", { id: b.dataset.delPack });
      packs = await invoke<Pack[]>("list_packs");
      render();
    };
  });
}

function bindDictionary() {
  document.getElementById("word-form")?.addEventListener("submit", async (e) => {
    e.preventDefault();
    const input = document.getElementById("word-in") as HTMLInputElement;
    const word = input.value.trim();
    if (!word) return;
    settings.dictionary.push(word);
    await persist();
    render();
  });
  document.querySelectorAll<HTMLButtonElement>("[data-del-word]").forEach((b) => {
    b.onclick = async () => {
      settings.dictionary.splice(Number(b.dataset.delWord), 1);
      await persist();
      render();
    };
  });
  document.getElementById("rep-form")?.addEventListener("submit", async (e) => {
    e.preventDefault();
    const from = (document.getElementById("rep-from") as HTMLInputElement).value.trim();
    const to = (document.getElementById("rep-to") as HTMLInputElement).value.trim();
    if (!from) return;
    settings.replacements.push({ from, to });
    await persist();
    render();
  });
  document.querySelectorAll<HTMLButtonElement>("[data-del-rep]").forEach((b) => {
    b.onclick = async () => {
      settings.replacements.splice(Number(b.dataset.delRep), 1);
      await persist();
      render();
    };
  });
}

async function onSaveSettings(e: Event) {
  e.preventDefault();
  const form = e.target as HTMLFormElement;
  const data = new FormData(form);
  settings.hotkey = String(data.get("hotkey") || settings.hotkey);
  settings.mode = (String(data.get("mode")) as Mode) || "hold";
  const mic = String(data.get("microphone") || "");
  settings.microphone = mic || null;
  settings.language = String(data.get("language") || "auto");
  settings.fallback_language = String(data.get("fallback_language") || "en");
  settings.theme = String(data.get("theme") || "system");
  settings.insert_mode = String(data.get("insert_mode") || "paste");
  settings.remove_fillers = data.get("remove_fillers") === "on";
  settings.spoken_corrections = data.get("spoken_corrections") === "on";
  settings.format_rules = data.get("format_rules") === "on";
  settings.launch_at_login = data.get("launch_at_login") === "on";
  settings.ai_rewrite = data.get("ai_rewrite") === "on";
  settings.ai_endpoint = String(data.get("ai_endpoint") || settings.ai_endpoint);
  settings.ai_model = String(data.get("ai_model") || settings.ai_model);
  settings.ai_key = String(data.get("ai_key") || "");
  settings.ai_tone = String(data.get("ai_tone") || "casual");
  await persist();
  applyTheme(settings.theme);
  const status = document.getElementById("save-status");
  if (status) status.textContent = "Saved";
}

async function persist() {
  await invoke("save_settings", { settings });
}

function bindOnboarding() {
  document.getElementById("ob-back")?.addEventListener("click", () => {
    onboardStep = Math.max(0, onboardStep - 1);
    render();
  });
  document.getElementById("ob-next")?.addEventListener("click", async () => {
    if (onboardStep === 2) {
      const lang = (document.getElementById("ob-lang") as HTMLSelectElement | null)?.value || "auto";
      settings.language = lang;
      await persist();
    }
    if (onboardStep === 3) {
      await downloadStarterPacks();
    }
    if (onboardStep >= 4) {
      await invoke("complete_onboarding");
      settings.onboarding_done = true;
      render();
      return;
    }
    onboardStep += 1;
    render();
    if (onboardStep === 3) void downloadStarterPacks();
  });
  document.getElementById("ob-mic")?.addEventListener("click", async () => {
    const status = document.getElementById("ob-mic-status");
    try {
      const msg = await invoke<string>("probe_microphone", { microphone: settings.microphone });
      if (status) status.textContent = msg;
    } catch (err) {
      if (status) status.textContent = String(err);
    }
  });
  document.getElementById("ob-ax")?.addEventListener("click", async () => {
    const status = document.getElementById("ob-mic-status");
    try {
      const info = await invoke<{ os: string }>("platform_info");
      if (info.os === "macos") {
        await invoke("open_privacy_settings", { kind: "accessibility" });
        if (status) status.textContent = "Allow OpenFlow in Accessibility, then continue.";
      } else if (status) {
        status.textContent = "Accessibility permission is required on macOS. On this system, paste uses the desktop session.";
      }
    } catch (err) {
      if (status) status.textContent = String(err);
    }
  });
  document.getElementById("ob-sample")?.addEventListener("click", async () => {
    const out = document.getElementById("ob-out");
    try {
      const done = await invoke<{ text: string }>("dictate_sample", { name: "english" });
      if (out) out.textContent = done.text;
      const box = document.getElementById("ob-try") as HTMLTextAreaElement | null;
      if (box && !box.value) box.value = done.text;
    } catch (err) {
      if (out) out.textContent = String(err);
    }
  });
  if (onboardStep === 3) paintOnboardPacks();
}

function paintOnboardPacks() {
  const box = document.getElementById("ob-dl");
  if (!box) return;
  const want = packs.filter((p) => ["vad", "lid", "para", "en-es-it-pt", "hi-mr-ur"].includes(p.id));
  box.innerHTML = want
    .map(
      (p) => `<article class="pack"><div><strong>${escapeHtml(p.label)}</strong><span>${escapeHtml(p.size_label)}</span><em data-progress="${p.id}">${p.installed ? "Installed" : "Waiting"}</em></div></article>`,
    )
    .join("");
}

async function downloadStarterPacks() {
  paintOnboardPacks();
  for (const id of ["vad", "lid", "para", "en-es-it-pt", "hi-mr-ur"]) {
    const pack = packs.find((p) => p.id === id);
    if (pack?.installed) continue;
    await invoke("download_pack", { id });
  }
  packs = await invoke<Pack[]>("list_packs");
  paintOnboardPacks();
}

function escapeHtml(s: string) {
  return s.replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]!));
}

boot().catch((err) => {
  app.innerHTML = `<pre class="boot-error">${String(err)}</pre>`;
});
