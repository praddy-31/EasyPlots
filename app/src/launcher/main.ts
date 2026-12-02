import { listen } from "@tauri-apps/api/event";
import * as api from "./api";
import * as browse from "./browse";
import * as live from "./live";
import { keepName, namedCommand, startNaming } from "./naming";
import { schedulePeek } from "./peek";
import {
  applyChoice,
  clearPick,
  dropLayer,
  enterMode,
  finishLayer,
  forgetFrom,
  NO_GROUPS,
  NO_STYLE,
  overlayLater,
  putLayers,
  startLayer,
  state,
  toggleY,
  WHOLE_TABLE,
  withOverlays,
} from "./state";
import { copyLayer, type Item, type Layer, type Mode, type Stage } from "./types";
import { changed, clearUndo, connectUndo, undo, type Snap } from "./undo";
import { closest, escapeHtml, fuzzy } from "./util";

const ICON = {
  file: "",
  chart: "",
  line: "",
  scatter: "",
  bar: "",
  area: "",
  numbers: "",
  dates: "",
  text: "",
  row: "",
  check: "",
  history: "",
  command: "",
  colour: "",
  option: "",
  saved: "",
  image: "",
  folder: "",
};

function splitPath(display: string): { label: string; folder?: string } {
  const sheetAt = display.indexOf(" › ");
  const path = sheetAt >= 0 ? display.slice(0, sheetAt) : display;
  const slash = path.lastIndexOf("/", path.endsWith("/") ? path.length - 2 : path.length);
  if (slash < 0) return { label: display };
  return { label: display.slice(slash + 1), folder: path.slice(0, slash + 1) };
}

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const panel = $<HTMLDivElement>("panel");
const query = $<HTMLTextAreaElement>("query");
const mirror = $<HTMLDivElement>("mirror");
const field = query.parentElement as HTMLDivElement;
const list = $<HTMLUListElement>("list");
const results = list.parentElement as HTMLDivElement;
const crumb = $<HTMLDivElement>("crumb");
const promptIcon = $<HTMLSpanElement>("prompt-icon");
const stageLabel = $<HTMLSpanElement>("stage");
const errorBox = $<HTMLDivElement>("error");
const errorText = $<HTMLDivElement>("error-text");
const previewBox = $<HTMLDivElement>("preview");
const grid = $<HTMLDivElement>("grid");
const plotImage = $<HTMLImageElement>("plot");
const status = $<HTMLDivElement>("status");
const adviceLine = $<HTMLDivElement>("advice");
let advice: (api.Advice & { command: string }) | null = null;
const footer = $<HTMLElement>("footer");
const hints = $<HTMLSpanElement>("hints");
const warning = $<HTMLSpanElement>("warning");

const KINDS: [string, string][] = [
  ["line", "lines through the points"],
  ["scatter", "points only"],
  ["bar", "bars from zero"],
  ["step", "steps between the points"],
  ["area", "filled down to zero"],
  ["hist", "histogram of the x column(s)"],
  ["box", "box plot: median, quartiles, outliers"],
  ["kde", "smooth density of the x column(s)"],
  ["violin", "box plot with the density's shape"],
  ["strip", "every value as a dot, per group"],
  ["heatmap", "a table of numbers as coloured cells"],
  ["contour", "lines of equal value over a grid"],
  ["polar", "angle (x) and radius (y) on a round plot"],
  ["fft", "spectrum: how strong each frequency is (x = time)"],
  ["resid", "residuals: each point's distance from its fit (add fit=)"],
  ["qq", "normal Q–Q plot of a fit's residuals (add fit=)"],
];
const KIND_LOOK: Record<string, [string, string]> = {
  line: [ICON.line, "var(--cyan)"],
  scatter: [ICON.scatter, "var(--magenta)"],
  bar: [ICON.bar, "var(--orange)"],
  step: [ICON.line, "var(--blue)"],
  area: [ICON.area, "var(--green)"],
  hist: [ICON.bar, "var(--yellow)"],
  box: [ICON.option, "var(--red)"],
  kde: [ICON.area, "var(--cyan)"],
  violin: [ICON.option, "var(--magenta)"],
  strip: [ICON.scatter, "var(--green)"],
  heatmap: [ICON.file, "var(--red)"],
  contour: [ICON.chart, "var(--green)"],
  polar: [ICON.chart, "var(--blue)"],
  fft: [ICON.bar, "var(--magenta)"],
  resid: [ICON.scatter, "var(--yellow)"],
  qq: [ICON.chart, "var(--yellow)"],
};
const PLANNED_KINDS: [string, string, string][] = [];
const TYPE_WORDS = new Set(KINDS.map((k) => k[0]));
const TYPE_START = new RegExp(`^(${KINDS.map((k) => k[0]).join("|")}|again|preset)\\s`, "i");

let columns: api.ColumnInfo[] = [];
let info: api.LauncherInfo | null = null;
let themeStamp = -1;
let previewed = "";
const adviceFix = () => (advice?.command === previewed ? advice.fix : null);
let lastSaved: api.SaveResult | null = null;
let errorSpan: [number, number] | null = null;
let errorFix: { start: number; end: number; text: string; command: string } | null = null;
let busy = false;
let requestId = 0;

function buildCommand(all: Layer[]): string {
  const parts: string[] = [];
  all.forEach((l, i) => {
    if (i === 0) parts.push(l.kind ?? "…");
    else {
      parts.push("+");
      if (l.kind && l.kind !== all[0].kind) parts.push(l.kind);
    }
    parts.push(l.file);
    if (l.x) parts.push(`x=${l.x}`);
    if (l.ys.length) parts.push(`${countsX(l.kind) ? "x" : "y"}=${l.ys.join(",")}`);
    if (l.z) parts.push(`z=${l.z}`);
  });
  const style = all.find((l) => l.style)?.style;
  if (style) parts.push(`--style=${style}`);
  return parts.join(" ");
}

function stepsFor(kind: string | null): Stage[] {
  switch (kind) {
    case "hist":
    case "kde":
      return ["y"];
    case "box":
    case "violin":
    case "strip":
      return columns.some((c) => c.kind === "text") ? ["y", "group"] : ["y"];
    case "heatmap":
    case "contour":
      return ["x", "y", "z"];
    default:
      return ["x", "y"];
  }
}

function countsX(kind: string | null): boolean {
  return kind === "hist" || kind === "kde";
}

function manyYs(kind: string | null): boolean {
  return !["heatmap", "contour"].includes(kind ?? "");
}

function words(text: string): [number, number][] {
  const out: [number, number][] = [];
  let start = -1;
  let quote = "";
  for (let i = 0; i <= text.length; i++) {
    const c = text[i];
    if (c === undefined || (!quote && /\s/.test(c))) {
      if (start >= 0) out.push([start, i]);
      start = -1;
      continue;
    }
    if (start < 0) start = i;
    if (quote && c === quote) quote = "";
    else if (!quote && (c === '"' || c === "'")) quote = c;
  }
  return out;
}

function highlight(text: string): string {
  const cls: string[] = new Array(text.length).fill("");
  let expectType = true;
  let expectFile = false;
  for (const [a, b] of words(text)) {
    const w = text.slice(a, b);
    let c = "";
    if (w === "+" || w === ";") {
      c = "tok-plus";
      expectType = true;
      expectFile = w === "+";
    } else if (expectType && TYPE_WORDS.has(w.toLowerCase())) {
      c = "tok-type";
      expectType = false;
      expectFile = true;
    } else if (w.startsWith("--")) {
      c = "tok-flag";
    } else if (w.includes("=")) {
      const eq = text.indexOf("=", a);
      for (let i = a; i <= eq; i++) cls[i] = "tok-key";
      expectType = false;
      continue;
    } else if (expectFile) {
      c = "tok-file";
      expectFile = false;
      expectType = false;
    } else if ((info?.flags ?? ["markers"]).includes(w.toLowerCase())) {
      c = "tok-flag";
    }
    for (let i = a; i < b; i++) cls[i] = c;
  }
  if (errorSpan) {
    const [s, e] = errorSpan;
    for (let i = s; i < Math.max(e, s + 1) && i < text.length; i++) cls[i] = "tok-err";
  }
  let html = "";
  let run = "";
  let runCls = cls[0] ?? "";
  for (let i = 0; i <= text.length; i++) {
    if (i === text.length || cls[i] !== runCls) {
      html += runCls ? `<span class="${runCls}">${escapeHtml(run)}</span>` : escapeHtml(run);
      run = "";
      runCls = cls[i] ?? "";
    }
    if (i < text.length) run += text[i];
  }
  return html;
}

const MAX_LINES = 3;
function fitLines() {
  const line = parseFloat(getComputedStyle(query).lineHeight) || 24;
  field.style.height = `${line}px`;
  const lines = Math.min(MAX_LINES, Math.max(1, Math.round(query.scrollHeight / line)));
  field.style.height = `${lines * line}px`;
}

/** Scroll a long command so the cursor is in view (setting the text doesn't, in WebKit). */
function revealCaret() {
  fitLines();
  const at = query.selectionEnd ?? query.value.length;
  if (at >= query.value.length) query.scrollTop = query.scrollHeight;
  else {
    const probe = document.createElement("div");
    probe.style.cssText = "position:absolute;visibility:hidden;white-space:pre-wrap;overflow-wrap:anywhere;" +
      `width:${query.clientWidth}px;line-height:${getComputedStyle(query).lineHeight}`;
    probe.textContent = query.value.slice(0, at) || " ";
    field.append(probe);
    const y = probe.offsetHeight;
    probe.remove();
    if (y > query.scrollTop + query.clientHeight || y - query.clientHeight / MAX_LINES < query.scrollTop) {
      query.scrollTop = Math.max(0, y - query.clientHeight);
    }
  }
  mirror.scrollTop = query.scrollTop;
}

function syncMirror() {
  if (state.mode === "picker") {
    field.classList.add("plain");
    fitLines();
    return;
  }
  field.classList.remove("plain");
  refold();
  mirror.innerHTML = `<div class="mirror-text">${highlight(query.value)}</div>`;
  fitLines();
  alignMirror();
  mirror.scrollTop = query.scrollTop;
}

/** WebKit's text box doesn't always fold its lines again when a word gets shorter: after
 *  `color=` wrapped onto a new line, deleting back to `colo` left it there, while the
 *  coloured copy moved it up, so the caret showed a line below the text. Nudging the
 *  width makes it lay the text out afresh. */
function refold() {
  query.style.width = "calc(100% - 1px)";
  void query.offsetWidth;
  query.style.width = "";
  void query.offsetWidth;
}

/** The coloured copy must fold its lines where the text box does, or the caret shows in
 *  the wrong place. The Mac's text box keeps a pixel or two at the line end for the caret,
 *  which a plain block doesn't, so a line that just fits in one folds in the other.
 *  Narrow the copy a pixel at a time until both have the same number of lines. */
let mirrorTrim = 0;
function alignMirror() {
  const lines = () => {
    const text = mirror.firstElementChild as HTMLElement | null;
    return text ? text.offsetHeight : 0;
  };
  if (!query.value) return;
  for (let i = 0; i < 6; i++) {
    const want = query.scrollHeight;
    const have = lines();
    if (have < want && mirrorTrim < 6) mirrorTrim++;
    else if (have > want && mirrorTrim > 0) mirrorTrim--;
    else break;
    mirror.style.paddingRight = `${mirrorTrim}px`;
  }
}

function hexToRgb(hex: string): [number, number, number] {
  const n = parseInt(hex.slice(1), 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

function applyTheme(theme: api.ThemeInfo) {
  themeStamp = theme.stamp;
  const dark = window.matchMedia("(prefers-color-scheme: dark)").matches;
  const t = dark ? theme.dark : theme.light;
  const root = document.documentElement.style;
  for (const [key, value] of Object.entries(t.colors)) {
    root.setProperty(`--${key.replace(/_/g, "-")}`, value);
  }
  const [r, g, b] = hexToRgb(t.colors.background ?? "#1e1e2e");
  root.setProperty("--panel", `rgba(${r}, ${g}, ${b}, ${theme.look?.opacity ?? info?.ui.opacity ?? 0.9})`);
  root.colorScheme = t.mode;
}

function applyAppearance(ui: api.UiSettings) {
  const root = document.documentElement.style;
  root.setProperty("--font", `"${ui.font}", "JetBrains Mono", ui-monospace, Menlo, monospace`);
  root.setProperty("--font-size", `${ui.font_size}px`);
  footer.hidden = !ui.hints && !(info?.warnings.length);
  hints.hidden = !ui.hints;
  applyTheme(ui.theme);
}

setInterval(async () => {
  if (!document.hasFocus()) return;
  const t = await api.currentTheme();
  if (t.stamp !== themeStamp) applyTheme(t);
}, 2000);
window.matchMedia("(prefers-color-scheme: dark)").addEventListener("change", () => {
  if (info) applyTheme(info.ui.theme);
});

function renderList() {
  list.innerHTML = "";
  state.items.forEach((item, i) => {
    const li = document.createElement("li");
    if (item.note) li.className = "note";
    else if (i === state.selected) li.className = "selected";
    const check = state.mode === "picker" && state.stage === "y" && !item.note
      ? `<span class="nf check" aria-hidden="true">${item.checked ? ICON.check : ""}</span>`
      : "";
    const icon = item.swatch
      ? `<span class="swatch" style="background:${escapeHtml(item.swatch)}"></span>`
      : `<span class="nf icon" aria-hidden="true" style="color:${item.iconColor ?? "var(--accent)"}">` +
        `${item.icon ?? ""}</span>`;
    li.innerHTML = `${check}${icon}<span class="label">${escapeHtml(item.label)}</span>` +
      (item.folder ? `<span class="folder"><bdi>${escapeHtml(item.folder)}</bdi></span>` : "") +
      (item.detail ? `<span class="detail">${escapeHtml(item.detail)}</span>` : "");
    li.addEventListener("mousedown", (e) => {
      e.preventDefault();
      if (item.note) return;
      state.selected = i;
      void choose();
    });
    list.appendChild(li);
  });
  list.querySelector("li.selected")?.scrollIntoView({ block: "nearest" });
  schedulePeek(state.mode === "picker" && state.stage === "file" ? state.items[state.selected]?.hit : undefined);
}

function setHints(pairs: [string, string][]) {
  hints.innerHTML = pairs.map(([k, t]) => `<span><kbd>${k}</kbd> ${t}</span>`).join("");
}

function setPrompt(icon: string, word: string) {
  promptIcon.textContent = icon;
  stageLabel.textContent = word;
}

function showError(e: api.PlotError | null, command = "") {
  if (!e) {
    errorFix = null;
    errorBox.hidden = true;
    panel.classList.remove("has-error");
    errorSpan = null;
    syncMirror();
    return;
  }
  errorSpan = e.start !== null && e.end !== null && command ? [e.start, e.end] : null;
  errorFix = e.fix && command ? { ...e.fix, command } : null;
  const hint = errorFix ? `⇥ puts in <b>${escapeHtml(errorFix.text)}</b>, then ↵` : "fix it and press ↵ again";
  errorText.innerHTML = `${escapeHtml(e.message)}<br><span class="hint">${hint}</span>`;
  errorBox.hidden = false;
  panel.classList.add("has-error");
  syncMirror();
}

function applyErrorFix() {
  if (!errorFix) return;
  const { start, end, text, command } = errorFix;
  query.value = command.slice(0, start) + text + command.slice(end);
  const caret = start + text.length;
  query.setSelectionRange(caret, caret);
  showError(null);
  revealCaret();
  void refreshCommand();
  changed(false);
  scheduleLive();
}

function updateCrumb() {
  if (state.mode === "picker") {
    const all = state.current ? [...state.layers, state.current] : state.layers;
    crumb.innerHTML = all.length
      ? escapeHtml(buildCommand(all))
      : `${escapeHtml(info?.data_dir ?? "your data folder")} · ` +
        "type a command such as <b>line data.csv</b> to skip picking";
  } else if (state.mode === "command") {
    crumb.textContent = query.value.trim() ? "command" : "recent commands";
  } else {
    crumb.textContent = state.mode === "saved"
      ? "saved"
      : state.mode === "browse"
      ? `saved plots in your plots folder · ${browse.plotCount()}`
      : "preview, not saved yet";
  }
}

function moveSelection(step: number) {
  const n = state.items.length;
  if (!n || state.items.every((i) => i.note)) return;
  do state.selected = (state.selected + step + n) % n;
  while (state.items[state.selected].note);
  renderList();
  if (state.mode === "picker") scheduleLive();
}

const BACK: [string, string][] = [["↵", "choose"], ["⌫", "back"], ["esc", "close"]];
const STAGE_HINTS: Record<Stage, [string, string][]> = {
  file: [["↵", "choose"], ["⌘E", "type a command · recent ones"], ["⌘P", "pin"], ["esc", "close"]],
  type: BACK,
  x: BACK,
  y: [["⇥", "tick"], ["↵", "done"], ["⌫", "back"], ["esc", "close"]],
  group: BACK,
  z: BACK,
  style: BACK,
};
const PLACEHOLDER: Record<Stage, string> = {
  file: "search CSV files…",
  type: "plot type",
  x: "x column",
  y: "y column(s)",
  group: "group by (a text column)",
  z: "value column (the colour)",
  style: "a saved look (⌘D on a preview keeps one)",
};

async function startPicker() {
  clearPick();
  showError(null);
  clip = await api.clipboardTable().catch(() => null);
  await enterStage("file");
}

async function enterStage(s: Stage) {
  await switchTo("picker", s);
  query.value = "";
  const asX = s === "y" && countsX(state.current?.kind ?? null);
  query.placeholder = asX ? "x column(s): the values to count" : PLACEHOLDER[s];
  setPrompt(ICON.chart, asX ? "x" : s);
  state.selected = 0;
  syncMirror();
  updateCrumb();
  setHints(s === "y" && !manyYs(state.current?.kind ?? null) ? BACK : STAGE_HINTS[s]);
  await refreshPicker();
  changed(false);
}

function columnItem(c: api.ColumnInfo, checked = false): Item {
  const look = {
    numbers: [ICON.numbers, "var(--blue)"],
    dates: [ICON.dates, "var(--magenta)"],
    text: [ICON.text, "var(--yellow)"],
  }[c.kind];
  return { label: c.name, detail: c.summary ?? c.kind, value: c.insert, icon: look[0], iconColor: look[1], checked };
}

function stagePool(s: Stage): api.ColumnInfo[] {
  const l = state.current;
  const numbers = columns.filter((c) => c.kind === "numbers");
  switch (s) {
    case "x":
      return columns;
    case "y":
      return numbers.filter((c) => c.insert !== l?.x);
    case "group":
      return columns.filter((c) => c.kind === "text");
    case "z":
      return numbers.filter((c) => c.insert !== l?.x && !l?.ys.includes(c.insert));
    default:
      return [];
  }
}

const CLIPBOARD = "\u0000clipboard";

let clip: { rows: number; columns: number } | null = null;

function fileHit(file: string, insert: string): api.FileHit {
  return { display: file, insert, file, sheet: null, guess: false };
}

const quoteName = (s: string) => (/[\s,"';]/.test(s) ? `"${s.replace(/"/g, '\\"')}"` : s);
const PRESET = "\u0000preset:";

function plainItem(label: string, detail: string, value: string | null, icon = ICON.row): Item {
  return { label, detail, value, icon, iconColor: "var(--light-foreground)" };
}

async function refreshPicker() {
  const q = query.value;
  const id = ++requestId;
  if (state.stage === "file") {
    const hits = await api.searchFiles(q);
    if (id !== requestId) return;
    state.items = hits.map((h) => ({
      ...splitPath(h.display),
      value: h.insert,
      icon: h.folder ? ICON.folder : ICON.file,
      iconColor: h.folder ? "var(--yellow)" : "var(--green)",
      detail: h.guess ? "did you mean?" : h.folder ? "folder · one panel per file" : h.sheet ? "sheet" : undefined,
      hit: h,
    }));
    const word = q.trim().toLowerCase();
    if (clip && (!word || "clipboard".startsWith(word) || "paste".startsWith(word))) {
      state.items.unshift({
        label: "Clipboard",
        detail: `${clip.rows} rows × ${clip.columns} columns · pasted`,
        value: CLIPBOARD,
        icon: ICON.file,
        iconColor: "var(--yellow)",
      });
    }
    if (!state.items.length) {
      state.items = [{
        label: info?.scanning
          ? "Looking for CSV files…"
          : `No CSV files match in ${info?.data_dir ?? "the data folder"}`,
        value: null,
        note: true,
      }];
    }
  } else if (state.stage === "type") {
    const first = state.layers[0]?.kind;
    let kinds = fuzzy(q, KINDS, (k) => k[0]);
    const guessing = !kinds.length && q.trim() !== "";
    if (guessing) kinds = closest(q, KINDS, (k) => k[0]);
    state.items = kinds.map(([k, d]) => ({
      label: k,
      detail: guessing ? "did you mean?" : first && k === first ? `${d} (same as first)` : d,
      value: k,
      icon: KIND_LOOK[k][0],
      iconColor: KIND_LOOK[k][1],
    }));
    if (!q.trim()) {
      for (const [k, icon, m] of PLANNED_KINDS) {
        const iconColor = "var(--dark-foreground)";
        state.items.push({ label: k, detail: `coming in ${m}`, value: null, icon, iconColor, note: true });
      }
      state.items.push(...(info?.presets ?? []).map((p) => ({
        label: `preset: ${p.name}`,
        detail: p.command,
        value: PRESET + p.name,
        icon: ICON.history,
        iconColor: "var(--yellow)",
      })));
    }
  } else if (state.stage === "style") {
    const names = fuzzy(q, info?.styles ?? [], (n) => n);
    const iconColor = "var(--magenta)";
    state.items = names.map((n) => ({ label: n, detail: `--style=${n}`, value: n, icon: ICON.colour, iconColor }));
    if (!q.trim()) state.items.unshift(plainItem("(no style)", "the usual look", NO_STYLE));
    if (!state.items.length) state.items = [{ label: `No style like "${q}"`, value: null, note: true }];
  } else {
    const pool = stagePool(state.stage);
    let found = fuzzy(q, pool, (c) => c.name);
    const guessing = !found.length && q.trim() !== "";
    if (guessing) found = closest(q, pool, (c) => c.name);
    const ticked = new Set(state.current?.ys ?? []);
    state.items = found.map((c) => {
      const item = columnItem(c, state.stage === "y" && ticked.has(c.insert));
      if (guessing) item.detail = "did you mean?";
      return item;
    });
    const kind = state.current?.kind ?? null;
    if (!q.trim()) {
      if (state.stage === "x" && (kind === "heatmap" || kind === "contour")) {
        state.items.unshift(plainItem("(whole table)", "the file is a grid of numbers", WHOLE_TABLE, ICON.file));
      } else if (state.stage === "x") {
        state.items.unshift(plainItem("(row number)", "1, 2, 3…", null));
      } else if (state.stage === "group") {
        state.items.unshift(plainItem("(no groups)", "one box per y column", NO_GROUPS));
      } else if (state.stage === "y" && manyYs(kind) && pool.length > 1) {
        const n = ticked.size;
        state.items.unshift({
          label: n ? `${n} ticked: ⇥ tick another, ↵ when done` : "⇥ ticks a column: tick several for one each",
          value: null,
          icon: ICON.check,
          iconColor: "var(--light-foreground)",
          note: true,
        });
      }
    }
    if (!state.items.length) {
      state.items = [{
        label: !pool.length ? "No number columns left in this file" : `No column like "${q}"`,
        value: null,
        note: true,
      }];
    }
  }
  state.selected = Math.min(state.selected, Math.max(0, state.items.length - 1));
  if (state.items[state.selected]?.note) state.selected = Math.max(0, state.items.findIndex((i) => !i.note));
  renderList();
  scheduleLive();
}

function nextStage(): Stage | null {
  if (!state.current) return null;
  const order = stageOrder(state.current);
  return order[order.indexOf(state.stage) + 1] ?? null;
}

async function choosePicker(item: Item) {
  if (item.note) return;
  if (state.stage === "file" && item.value === CLIPBOARD) {
    try {
      const file = await api.saveClipboard();
      const insert = quoteName(file);
      await choosePicker({ label: file, value: insert, hit: fileHit(file, insert) });
    } catch (e) {
      showError(e as api.PlotError);
    }
    return;
  }
  if (state.stage === "file" && item.value) {
    try {
      columns = (await api.listColumns(item.hit?.file ?? item.label, item.hit?.sheet ?? null)).columns;
    } catch (e) {
      showError(e as api.PlotError);
      return;
    }
    showError(null);
    startLayer(item.value, item.hit?.file ?? item.label);
    await enterStage("type");
    return;
  }
  if (!state.current) return;
  if (state.stage === "type" && item.value?.startsWith(PRESET)) {
    try {
      const command = await api.applyPreset(item.value.slice(PRESET.length), state.current.display);
      dropLayer();
      await enterCommand(command + " ");
    } catch (e) {
      showError(e as api.PlotError);
    }
    return;
  }
  if (state.stage === "type" && !item.value) return;
  applyChoice(state.current, state.stage, item.value, columns);
  if (state.stage === "y" && !state.current.ys.length) return;
  const next = nextStage();
  if (next) {
    await enterStage(next);
    return;
  }
  finishLayer();
  await enterCommand(buildCommand(state.layers) + " ");
}

function stageOrder(l: Layer): Stage[] {
  const columns = l.table ? stepsFor(l.kind).slice(0, 1) : stepsFor(l.kind);
  return ["file", "type", ...columns, ...(info?.styles.length ? ["style" as Stage] : [])];
}

async function pickDropped(files: string[]) {
  const [first, ...rest] = files.map(quoteName);
  overlayLater(rest);
  await choosePicker({ label: files[0], value: first, hit: fileHit(files[0], first) });
  if (rest.length) {
    const more = `${rest.length} more file${rest.length > 1 ? "s" : ""}`;
    crumb.textContent = `${buildCommand([state.current!])} + ${more}`;
  }
}

async function backPicker() {
  if (!state.current) return;
  const order = stageOrder(state.current);
  const back = order[order.indexOf(state.stage) - 1];
  if (!back) return;
  forgetFrom(back);
  await enterStage(back);
}

const COMMAND_HINTS: [string, string][] = [["↵", "preview"], ["⇥", "accept"], ["⌘E", "picker"], ["esc", "close"]];

async function enterCommand(text: string) {
  await switchTo("command");
  setPrompt(ICON.command, "cmd");
  query.placeholder = "line, hist, heatmap… · again <plot> · preset <name> <file>";
  if (query.value !== text) {
    query.value = text;
    query.setSelectionRange(text.length, text.length);
  }
  revealCaret();
  setHints(COMMAND_HINTS);
  syncMirror();
  updateCrumb();
  scheduleLive();
  await refreshCommand();
  changed(false);
}

async function refreshCommand() {
  const text = query.value;
  const id = ++requestId;
  updateCrumb();
  if (!text.trim()) {
    const iconColor = "var(--yellow)";
    state.items = (info?.history ?? []).map((c) => ({ label: c, value: c, icon: ICON.history, iconColor }));
    if (!state.items.length) {
      const label = "No commands yet — start with a plot type such as line or hist";
      state.items = [{ label, value: null, note: true }];
    }
  } else {
    const c = await api.complete(text, query.selectionStart ?? text.length);
    if (id !== requestId) return;
    state.items = c.items.map((s) => suggestionItem(s, [c.start, c.end]));
    const word = text.slice(c.start, c.end).toLowerCase();
    if (word.startsWith("color=") || word.startsWith("colour=")) {
      state.items.push({
        label: "Pick a colour…",
        detail: "the macOS colour panel",
        value: "\u0000colour",
        icon: ICON.colour,
        iconColor: "var(--accent)",
        range: [c.start, c.end],
      });
    }
  }
  state.selected = 0;
  renderList();
}

function suggestionItem(s: api.Suggestion, range: [number, number]): Item {
  const item: Item = { label: s.label, detail: s.detail, value: s.insert, range };
  if (/^#[0-9a-f]{6}$/i.test(s.detail)) item.swatch = s.detail;
  else if (s.detail === "file") {
    Object.assign(item, { ...splitPath(s.label), icon: ICON.file, iconColor: "var(--green)", detail: "" });
  }
  else if (s.detail === "numbers" || s.detail === "dates" || s.detail === "text") {
    Object.assign(item, columnItem({ name: s.label, insert: s.insert, kind: s.detail }), { value: s.insert, range });
  } else if (TYPE_WORDS.has(s.label)) {
    Object.assign(item, { icon: KIND_LOOK[s.label][0], iconColor: KIND_LOOK[s.label][1] });
  }
  else if (s.detail === "saved plot") Object.assign(item, { icon: ICON.image, iconColor: "var(--green)" });
  else Object.assign(item, { icon: ICON.option, iconColor: "var(--blue)" });
  return item;
}

async function acceptSuggestion() {
  const item = state.items[state.selected];
  if (!item || item.note || item.value === null) return;
  if (item.value === "\u0000colour" && item.range) {
    pickColour(item.range);
    return;
  }
  if (!item.range) {
    query.value = item.value;
  } else {
    const [a, b] = item.range;
    const t = query.value;
    query.value = t.slice(0, a) + item.value + t.slice(b);
    const caret = a + item.value.length;
    query.setSelectionRange(caret, caret);
  }
  revealCaret();
  showError(null);
  syncMirror();
  await refreshCommand();
  changed(false);
  scheduleLive();
}

async function runPreview(command: string) {
  const text = command.trim();
  if (busy || !text) return;
  busy = true;
  const stillAwaited = untilFreshStart();
  setHints([["", "drawing…"]]);
  try {
    const p = await api.preview(text);
    if (!stillAwaited()) {
      await api.endPreview();
      return;
    }
    if (info) info.history = [text, ...info.history.filter((c) => c !== text)];
    showError(null);
    query.value = text;
    previewed = text;
    showPreview(p);
  } catch (e) {
    if (!stillAwaited()) return;
    const err = e as api.PlotError;
    if (state.mode !== "command") await enterCommand(text);
    showError(err, query.value);
    if (err.start !== null && err.end !== null) query.setSelectionRange(err.start, err.end);
    setHints(COMMAND_HINTS);
  } finally {
    busy = false;
  }
}

function showPreview(p: api.Preview) {
  void switchTo("preview");
  lastSaved = null;
  panel.classList.remove("saved");
  results.hidden = true;
  previewBox.hidden = false;
  plotImage.src = p.image;
  status.innerHTML = `<span class="path">not saved yet</span><span>${Math.round(p.millis)} ms</span>`;
  advice = p.advice.length ? { ...p.advice[0], command: previewed } : null;
  adviceLine.hidden = !advice;
  adviceLine.replaceChildren();
  if (advice) {
    const text = Object.assign(document.createElement("span"), {
      className: "text",
      textContent: `hint: ${advice.text}`,
      title: advice.text,
    });
    adviceLine.append(text);
    if (adviceFix()) {
      const key = Object.assign(document.createElement("span"), { className: "key", textContent: "⇥ apply" });
      adviceLine.append(key);
    }
  }
  setPrompt(ICON.image, "plot");
  setHints(PREVIEW_HINTS());
  syncMirror();
  updateCrumb();
}

const PREVIEW_HINTS = (): [string, string][] => [
  ["↵", `save ${(info?.format ?? "png").toUpperCase()}`],
  ...(adviceFix() ? ([["⇥", "apply hint"]] as [string, string][]) : []),
  ["⌘1 ⌘2 ⌘3", "PNG · PDF · SVG"],
  ["⌘⇧S", "save as…"],
  ["⌘C", "copy"],
  ["⌘⇧C", "copy the numbers"],
  ["⌘R", "redraw"],
  ["⌘D", "keep the look"],
  ["⌘⇧D", "keep as preset"],
  ["esc", "close"],
];

const LEAVES_PREVIEW: Mode[] = ["picker", "command", "browse"];

async function switchTo(mode: Mode, stage?: Stage) {
  if (LEAVES_PREVIEW.includes(mode)) await leavePreview();
  enterMode(mode, stage);
}

async function leavePreview() {
  if (state.mode === "browse") {
    grid.hidden = true;
    results.hidden = false;
    await api.endPreview();
    return;
  }
  if (state.mode !== "preview" && state.mode !== "saved" && state.mode !== "name") return;
  previewBox.hidden = true;
  results.hidden = false;
  panel.classList.remove("saved");
  previewed = "";
  await api.endPreview();
}

async function enterBrowse() {
  await switchTo("browse");
  results.hidden = true;
  grid.hidden = false;
  live.coverLive();
  query.value = "";
  query.placeholder = "search saved plots (name or command)…";
  setPrompt(ICON.image, "plots");
  setHints([
    ["↵", "edit again"],
    ["⌘↵", "open"],
    ["← ↑ ↓ →", "move"],
    ["⌘E", "picker"],
    ["esc", "close"],
  ]);
  syncMirror();
  showError(null);
  await api.growLauncher();
  await browse.loadPlots();
  updateCrumb();
  browse.renderGrid(query.value);
}

async function reopenPlot(open: boolean) {
  const p = browse.chosenPlot();
  if (!p) return;
  if (open) {
    await api.openPlot(p.path, false);
    await close();
    return;
  }
  await enterCommand(p.command + " ");
}

browse.onPlotPicked((open) => void reopenPlot(open));

async function afterSave(r: api.SaveResult | null) {
  if (!r) return;
  if (r.after_save !== "thumbnail") {
    await close();
    return;
  }
  void switchTo("saved");
  lastSaved = r;
  panel.classList.add("saved");
  status.innerHTML = `<span class="path">${escapeHtml(r.shown_path)}</span>`;
  setPrompt(ICON.saved, "saved");
  setHints([
    ["↵", "open"],
    ["⌘↵", "Finder"],
    ["⌘1 ⌘2 ⌘3", "copy as PNG · PDF · SVG"],
    ["⌘⇧S", "save as…"],
    ["esc", "close"],
  ]);
  updateCrumb();
}

async function save(asNew: boolean, format: string | null = null) {
  if (busy) return;
  busy = true;
  const stillAwaited = untilFreshStart();
  try {
    const r = asNew ? await api.savePreviewAs() : await api.savePreview(format);
    if (stillAwaited()) await afterSave(r);
  } catch (e) {
    if (stillAwaited()) showError(e as api.PlotError);
  } finally {
    busy = false;
  }
}

async function usePreset(text: string) {
  const m = /^preset\s+(\S+)\s+(.+)$/i.exec(text);
  if (!m) {
    showError({ message: "type preset NAME FILE, e.g. preset thesis run_4.csv", start: null, end: null });
    return;
  }
  try {
    const command = await api.applyPreset(m[1], m[2].replace(/^"(.*)"$/, "$1"));
    await enterCommand(command);
    await runPreview(command);
  } catch (e) {
    showError(e as api.PlotError);
  }
}

function enterNaming(kind: "style" | "preset") {
  startNaming(kind, previewed);
  void switchTo("name");
  query.value = "";
  query.placeholder = kind === "style"
    ? "name this look (one word), ↵ to keep it as a style"
    : "name this preset (one word), ↵ to keep the whole command";
  setPrompt(kind === "style" ? ICON.colour : ICON.history, kind);
  setHints([["↵", "keep"], ["esc", "close"]]);
  syncMirror();
  query.focus();
}

async function finishNaming() {
  const name = query.value.trim();
  try {
    const done = await keepName(name, info);
    void switchTo("preview");
    query.value = namedCommand();
    setPrompt(ICON.image, "plot");
    setHints(PREVIEW_HINTS());
    syncMirror();
    status.innerHTML = `<span class="path">${done}</span>`;
    showError(null);
  } catch (e) {
    showError(e as api.PlotError);
  }
}

function pickerCandidate(): string | null {
  if (!state.current || state.stage === "file") return null;
  const item = state.items[state.selected];
  if (state.stage === "type" && (!item?.value || item.value.startsWith(PRESET))) return null;
  const l: Layer = { ...state.current, ys: [...state.current.ys] };
  if (item && !item.note) applyChoice(l, state.stage, item.value, columns);
  if (!l.kind) return null;
  return buildCommand([...state.layers, ...withOverlays(l)]);
}

function liveText(): string | null {
  const text = state.mode === "command" ? query.value.trim() : state.mode === "picker" ? pickerCandidate() : null;
  return !text || /^(again|preset)\b/i.test(text) ? null : text;
}

function scheduleLive() {
  live.scheduleLive(info?.live_preview ?? false, liveText);
}

function pickColour(range: [number, number]) {
  const input = Object.assign(document.createElement("input"), { type: "color" });
  input.style.position = "fixed";
  input.style.opacity = "0";
  document.body.append(input);
  void api.holdOpen(true);
  const done = () => {
    void api.holdOpen(false);
    input.remove();
    query.focus();
  };
  input.addEventListener("change", () => {
    const t = query.value;
    const word = t.slice(range[0], range[1]);
    const key = word.split("=")[0] || "color";
    const insert = `${key}=${input.value} `;
    query.value = t.slice(0, range[0]) + insert + t.slice(range[1]);
    const caret = range[0] + insert.length;
    query.setSelectionRange(caret, caret);
    syncMirror();
    void refreshCommand();
    done();
  });
  input.addEventListener("blur", () => setTimeout(done, 300));
  input.click();
}

async function recall(plot: string) {
  try {
    const command = await api.recallPlot(plot);
    showError(null);
    await enterCommand(command + " ");
  } catch (e) {
    showError(e as api.PlotError);
  }
}

function snapshot(): Snap | null {
  if (state.mode !== "picker" && state.mode !== "command" && state.mode !== "preview") return null;
  return {
    mode: state.mode === "picker" ? "picker" : "command",
    stage: state.stage,
    text: state.mode === "preview" ? previewed : query.value,
    caret: query.selectionEnd ?? query.value.length,
    layers: state.layers.map(copyLayer),
    current: state.current && copyLayer(state.current),
  };
}

async function restore(s: Snap) {
  putLayers(s.layers, s.current);
  if (s.mode === "picker") {
    await enterStage(s.stage);
    query.value = s.text;
    await refreshPicker();
  } else {
    await enterCommand(s.text);
  }
  query.setSelectionRange(s.caret, s.caret);
  revealCaret();
  syncMirror();
  showError(null);
}

connectUndo(snapshot, restore);

const DRAFT_MINUTES = 10;
let lastUsed = 0;
let freshNext = false;
let session = 0;

/** A token for one request: an answer arriving after a fresh start is ignored. */
function untilFreshStart(): () => boolean {
  const started = session;
  return () => started === session;
}

let pinned = false;
function setPinned(on: boolean) {
  pinned = on;
  $<HTMLSpanElement>("pin").hidden = !on;
  void api.setPinned(on);
  if (on) crumb.textContent = "pinned: drag files from Finder onto this window · ⌘P unpins";
  else updateCrumb();
}

async function close() {
  if (pinned) setPinned(false);
  freshNext = true;
  await api.hideLauncher();
}

async function loadInfo() {
  info = await api.launcherInfo();
  warning.textContent = info.warnings.map((w) => w.split("\n")[0]).join(" · ");
  warning.title = info.warnings.join("\n");
  applyAppearance(info.ui);
  if (!info.live_preview) live.hideLive();
}

async function reset() {
  session++;
  clearUndo();
  busy = false;
  await leavePreview();
  previewBox.hidden = true;
  grid.hidden = true;
  results.hidden = false;
  panel.classList.remove("saved");
  previewed = "";
  showError(null);
  await loadInfo();
  lastSaved = null;
  live.hideLive();
  clearPick();
  if (info!.mode === "command") await enterCommand("");
  else await startPicker();
  query.focus();
}

async function shown(dropped: string[] = []) {
  if (pinned && !dropped.length) setPinned(false);
  if (dropped.length) {
    freshNext = false;
    await reset();
    await pickDropped(dropped);
    return;
  }
  const stale = Date.now() - lastUsed > DRAFT_MINUTES * 60_000;
  if (freshNext || stale || state.mode === "saved" || state.mode === "name") {
    freshNext = false;
    await reset();
    return;
  }
  await loadInfo();
  if (state.mode === "preview") await enterCommand(previewed || query.value);
  else if (state.mode === "browse") await enterBrowse();
  else if (state.mode === "picker") {
    if (state.stage === "file") clip = await api.clipboardTable().catch(() => null);
    await refreshPicker();
  }
  query.focus();
  revealCaret();
}

async function choose() {
  const item = state.items[state.selected];
  if (state.mode === "command") {
    const again = /^again\s+(.+)$/i.exec(query.value.trim());
    if (/^again$/i.test(query.value.trim())) await enterBrowse();
    else if (!query.value.trim() && item?.value && !item.range) await runPreview(item.value);
    else if (again) await recall(again[1].replace(/^"(.*)"$/, "$1"));
    else if (/^preset\s+/i.test(query.value.trim())) await usePreset(query.value.trim());
    else await runPreview(query.value);
  } else if (state.mode === "picker" && item) {
    await choosePicker(item);
  }
}

for (const ev of ["keydown", "input", "mousedown"]) {
  document.addEventListener(ev, () => (lastUsed = Date.now()), true);
}

query.addEventListener("input", () => {
  if (/[\r\n]/.test(query.value)) {
    const at = query.selectionEnd ?? query.value.length;
    query.value = query.value.replace(/\r\n?|\n/g, " ");
    query.setSelectionRange(at, at);
  }
  fitLines();
  if (state.mode === "browse") {
    browse.filterGrid(query.value);
    return;
  }
  if (state.mode === "name") {
    syncMirror();
    return;
  }
  if (state.mode === "preview" || state.mode === "saved") {
    void enterCommand(query.value);
    return;
  }
  showError(null);
  if (state.mode === "picker") {
    if (state.stage === "file" && TYPE_START.test(query.value)) {
      void enterCommand(query.value);
      return;
    }
    if (state.stage !== "file" && state.stage !== "type" && /^[a-z0-9-]+=/i.test(query.value)) {
      const built = state.current?.kind ? buildCommand([...state.layers, state.current]) : null;
      if (built) {
        void enterCommand(`${built} ${query.value}`);
        return;
      }
    }
    void refreshPicker();
  } else {
    syncMirror();
    void refreshCommand();
    scheduleLive();
  }
  changed(true);
});

query.addEventListener("scroll", () => {
  mirror.scrollTop = query.scrollTop;
});

query.addEventListener("keyup", (e) => {
  mirror.scrollTop = query.scrollTop;
  if (state.mode === "command" && ["ArrowLeft", "ArrowRight", "Home", "End"].includes(e.key)) {
    void refreshCommand();
  }
});

function statusNote(text: string) {
  status.lastElementChild?.replaceWith(Object.assign(document.createElement("span"), { textContent: text }));
}

document.addEventListener("keydown", (e) => {
  const key = e.key;
  const cmd = e.metaKey;
  if (key === "Escape") {
    e.preventDefault();
    void close();
    return;
  }

  if (state.mode === "name") {
    if (key === "Enter") {
      e.preventDefault();
      void finishNaming();
    }
    return;
  }
  if (cmd && key.toLowerCase() === "z") {
    e.preventDefault();
    void undo(e.shiftKey);
    return;
  }
  if (cmd && key.toLowerCase() === "p") {
    e.preventDefault();
    setPinned(!pinned);
    return;
  }
  if (cmd && key.toLowerCase() === "o") {
    e.preventDefault();
    void enterBrowse();
    return;
  }
  if (state.mode === "browse") {
    if (key.startsWith("Arrow")) {
      e.preventDefault();
      browse.moveInGrid(key);
    } else if (key === "Enter") {
      e.preventDefault();
      void reopenPlot(cmd);
    } else if (cmd && key.toLowerCase() === "e") {
      e.preventDefault();
      void startPicker();
    }
    return;
  }
  if (state.mode === "preview" || state.mode === "saved") {
    const hasSelection = query.selectionStart !== query.selectionEnd;
    const formats: Record<string, string> = { "1": "png", "2": "pdf", "3": "svg" };
    if (cmd && key.toLowerCase() === "s") {
      e.preventDefault();
      void save(e.shiftKey || state.mode === "saved");
    } else if (cmd && formats[key]) {
      e.preventDefault();
      void save(false, formats[key]);
    } else if (cmd && key.toLowerCase() === "d" && previewed) {
      e.preventDefault();
      enterNaming(e.shiftKey ? "preset" : "style");
    } else if (cmd && e.shiftKey && key.toLowerCase() === "c" && !hasSelection) {
      e.preventDefault();
      void api.copyPreviewData().then(() => {
        statusNote("numbers copied as a table");
      }).catch((err: api.PlotError) => showError(err));
    } else if (cmd && key.toLowerCase() === "c" && !hasSelection) {
      e.preventDefault();
      void api.copyPreview().then(() => {
        statusNote("image copied");
      });
    } else if (key === "Tab") {
      e.preventDefault();
      const fix = adviceFix();
      if (fix && !e.shiftKey) {
        query.value = fix;
        void runPreview(fix).then(() => changed(false));
      }
    } else if (cmd && key.toLowerCase() === "r") {
      e.preventDefault();
      void runPreview(query.value.trim() || previewed);
    } else if (key === "Enter") {
      e.preventDefault();
      if (state.mode === "saved" && lastSaved) {
        void api.openPlot(lastSaved.path, cmd).then(close);
      } else if (query.value.trim() === previewed) {
        void save(false);
      } else {
        void runPreview(query.value);
      }
    }
    return;
  }

  if (key === "e" && cmd) {
    e.preventDefault();
    if (state.mode === "picker") {
      const all = state.current ? [...state.layers, state.current] : state.layers;
      const partial = buildCommand(all).replace(/^… /, "line ");
      void enterCommand(state.layers.length || state.current ? partial + " " : "");
    } else {
      void startPicker();
    }
    return;
  }
  if (key === "ArrowDown" || key === "ArrowUp") {
    e.preventDefault();
    moveSelection(key === "ArrowDown" ? 1 : -1);
    return;
  }
  if (key === "Tab") {
    e.preventDefault();
    if (state.mode === "command" && errorFix && errorFix.command === query.value) applyErrorFix();
    else if (state.mode === "command") void acceptSuggestion();
    else if (state.mode === "picker" && state.stage === "y" && state.current && manyYs(state.current.kind)) {
      const item = state.items[state.selected];
      if (item && !item.note && item.value) {
        toggleY(item.value);
        updateCrumb();
        void refreshPicker();
        changed(false);
      }
    }
    return;
  }
  if (key === "Enter") {
    e.preventDefault();
    void choose();
    return;
  }
  if (key === "Backspace" && state.mode === "picker" && !query.value) {
    e.preventDefault();
    void backPicker();
  }
});

window.addEventListener("focus", () => query.focus());
document.addEventListener("mousedown", (e) => {
  if (e.target !== query) {
    e.preventDefault();
    query.focus();
  }
});

let showing: Promise<void> = Promise.resolve();
void listen<string[] | null>("launcher-shown", (e) => {
  showing = shown(e.payload ?? []);
});
void listen<string>("launcher-command", async (e) => {
  await showing;
  await enterCommand(e.payload);
  await runPreview(e.payload);
});
void listen("config-changed", () => void loadInfo());
void listen<boolean>("drag-over", (e) => panel.classList.toggle("dropping", e.payload));
void listen("files-updated", async () => {
  if (info) info.scanning = false;
  if (state.mode === "picker" && state.stage === "file") await refreshPicker();
});

void reset();
