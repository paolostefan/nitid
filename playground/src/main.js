import { basicSetup } from "codemirror";
import { indentWithTab } from "@codemirror/commands";
import { EditorView, keymap } from "@codemirror/view";
import init, { transpile, version as wasmVersion } from "../../wasm/pkg/nitid_wasm.js";
import examples from "./examples.json";
import { nitidHighlight, nitidLanguage, nitidTheme } from "./nitid-mode.js";

const $ = (id) => document.getElementById(id);
const editorHost = $("editor");
const examplesSelect = $("examples");
const tabsHost = $("tabs");
const output = $("output");
const diagnostics = $("diagnostics");
const status = $("status");
const versionLabel = $("version");
const toast = $("toast");
const shareButton = $("share");
const copyButton = $("copy");

const DEBOUNCE_MS = 180;

/** Latest compiler result; `null` before the first run. */
let result = null;
let activeTab = null;
let compilerReady = false;
let pending = 0;

// ── Editor ─────────────────────────────────────────────────

const view = new EditorView({
  doc: "",
  extensions: [
    basicSetup,
    nitidLanguage,
    nitidTheme,
    nitidHighlight,
    keymap.of([indentWithTab, { key: "Mod-Enter", run: () => (runNow(), true) }]),
    EditorView.updateListener.of((update) => {
      if (update.docChanged) schedule();
    }),
  ],
  parent: editorHost,
});

function setSource(source) {
  view.dispatch({
    changes: { from: 0, to: view.state.doc.length, insert: source },
  });
}

function schedule() {
  clearTimeout(pending);
  pending = setTimeout(runNow, DEBOUNCE_MS);
}

function runNow() {
  clearTimeout(pending);
  if (!compilerReady) return;

  const source = view.state.doc.toString();
  const started = performance.now();
  let parsed;
  try {
    parsed = JSON.parse(transpile(source));
  } catch (error) {
    showCrash(`the compiler returned malformed output: ${error.message}`);
    return;
  }

  result = parsed;
  if (!result.version) result.version = wasmVersion();
  versionLabel.textContent = `nitid ${result.version}`;

  render(performance.now() - started);
}

// ── Rendering ──────────────────────────────────────────────

function render(elapsedMs) {
  const files = result.c_files || [];
  const diagnosticsList = result.diagnostics || [];

  const available = [...files.map((file) => file.name), "CMakeLists.txt"];
  if (!available.includes(activeTab)) activeTab = available[0];

  renderTabs(available);
  renderOutput(files);
  renderDiagnostics(diagnosticsList);

  if (diagnosticsList.length > 0) {
    status.textContent = "compiler error";
    status.className = "error";
  } else {
    const count = files.length;
    status.textContent = `${count} C file${count === 1 ? "" : "s"} · ${Math.round(elapsedMs)} ms`;
    status.className = "ok";
  }
}

function renderTabs(names) {
  tabsHost.replaceChildren();
  for (const name of names) {
    const button = document.createElement("button");
    button.type = "button";
    button.textContent = name;
    button.setAttribute("role", "tab");
    button.setAttribute("aria-selected", String(name === activeTab));
    button.addEventListener("click", () => {
      activeTab = name;
      renderTabs(names);
      renderOutput(result.c_files || []);
    });
    tabsHost.append(button);
  }
}

function currentContent(files) {
  if (!result) return "";
  if (activeTab === "CMakeLists.txt") return result.cmake || "";
  return files.find((file) => file.name === activeTab)?.content ?? "";
}

function renderOutput(files) {
  const text = currentContent(files);
  output.textContent = text;
  if (text) {
    output.classList.remove("is-empty");
  } else {
    output.classList.add("is-empty");
    output.textContent =
      (result?.diagnostics || []).length > 0
        ? "No C emitted. Fix the diagnostic below."
        : "Waiting for input…";
  }
}

function renderDiagnostics(list) {
  diagnostics.replaceChildren();
  if (list.length === 0) {
    diagnostics.hidden = true;
    diagnostics.className = "diagnostics";
    return;
  }

  const diagnostic = list[0];
  diagnostics.hidden = false;
  diagnostics.className = "diagnostics error";

  const where = document.createElement("span");
  where.className = "where";
  where.textContent = `${diagnostic.file}:${diagnostic.line}:${diagnostic.col}`;

  const message = document.createElement("span");
  message.className = "message";
  message.textContent = `error: ${diagnostic.message}`;

  diagnostics.append(where, message);

  if (diagnostic.hint) {
    const hint = document.createElement("span");
    hint.className = "hint";
    hint.textContent = `hint: ${diagnostic.hint}`;
    diagnostics.append(hint);
  }
}

function showCrash(message) {
  output.classList.add("is-empty");
  output.textContent = message;
  status.textContent = "playground error";
  status.className = "error";
  diagnostics.hidden = true;
}

// ── Examples ───────────────────────────────────────────────

for (const example of examples) {
  const option = document.createElement("option");
  option.value = example.name;
  option.textContent = `${example.name}.nt`;
  examplesSelect.append(option);
}

examplesSelect.addEventListener("change", () => {
  const example = examples.find((item) => item.name === examplesSelect.value);
  if (!example) return;
  setSource(example.source);
  history.replaceState(null, "", location.pathname + location.search);
});

// ── Share links ────────────────────────────────────────────
//
// The whole source travels in the URL fragment, deflated when the browser has
// CompressionStream. Nothing is uploaded: the fragment never leaves the page.

function toBase64Url(bytes) {
  let binary = "";
  for (const byte of bytes) binary += String.fromCharCode(byte);
  return btoa(binary).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
}

function fromBase64Url(text) {
  const padded = text.replace(/-/g, "+").replace(/_/g, "/");
  const binary = atob(padded + "=".repeat((4 - (padded.length % 4)) % 4));
  const bytes = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i += 1) bytes[i] = binary.charCodeAt(i);
  return bytes;
}

async function compress(bytes) {
  if (typeof CompressionStream !== "function") return null;
  try {
    const stream = new Blob([bytes]).stream().pipeThrough(new CompressionStream("deflate-raw"));
    return new Uint8Array(await new Response(stream).arrayBuffer());
  } catch {
    return null;
  }
}

async function decompress(bytes) {
  if (typeof DecompressionStream !== "function") return null;
  try {
    const stream = new Blob([bytes]).stream().pipeThrough(new DecompressionStream("deflate-raw"));
    return new Uint8Array(await new Response(stream).arrayBuffer());
  } catch {
    return null;
  }
}

async function encodeSource(source) {
  const bytes = new TextEncoder().encode(source);
  const compressed = await compress(bytes);
  return compressed ? `z${toBase64Url(compressed)}` : `p${toBase64Url(bytes)}`;
}

async function decodeSource(payload) {
  const bytes = fromBase64Url(payload.slice(1));
  const raw = payload[0] === "z" ? await decompress(bytes) : bytes;
  return raw ? new TextDecoder().decode(raw) : null;
}

shareButton.addEventListener("click", async () => {
  const payload = await encodeSource(view.state.doc.toString());
  const url = new URL(location.href);
  url.hash = payload;
  history.replaceState(null, "", url);

  try {
    await navigator.clipboard.writeText(url.toString());
    showToast("Link copied");
  } catch {
    showToast("Link is in the address bar");
  }
});

function showToast(message) {
  toast.textContent = message;
  toast.hidden = false;
  clearTimeout(showToast.timer);
  showToast.timer = setTimeout(() => {
    toast.hidden = true;
  }, 1800);
}

// ── Copy output ────────────────────────────────────────────

copyButton.addEventListener("click", async () => {
  const text = currentContent(result?.c_files || []);
  if (!text) return;
  try {
    await navigator.clipboard.writeText(text);
    showToast(`Copied ${activeTab}`);
  } catch {
    showToast("Copy failed");
  }
});

// ── Boot ───────────────────────────────────────────────────

async function boot() {
  const payload = location.hash.slice(1);
  let initial = examples[0]?.source ?? "";

  if (payload.length > 1 && (payload[0] === "z" || payload[0] === "p")) {
    try {
      const decoded = await decodeSource(payload);
      if (decoded !== null) initial = decoded;
    } catch {
      // A malformed fragment falls back to the first example.
    }
  }

  if (examples[0]) examplesSelect.value = examples[0].name;
  setSource(initial);

  try {
    await init();
    compilerReady = true;
    // `version()` crosses into the wasm module, so it must wait for `init()`.
    versionLabel.textContent = `nitid ${wasmVersion()}`;
    runNow();
  } catch (error) {
    showCrash(`could not load the compiler: ${error.message}`);
  }
}

boot();
