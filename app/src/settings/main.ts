import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { helpView } from "./help";
import { tryItView } from "./tryit";
import { FALLBACK, forAppearance, paint, type UiTheme } from "./theme";

type Kind =
  | { type: "text" }
  | { type: "suggest"; options: string[] }
  | { type: "number"; min: number; max: number; step: number }
  | { type: "whole"; min: number; max: number }
  | { type: "bool" }
  | { type: "choice"; options: string[] }
  | { type: "hotkey" }
  | { type: "folder" };

interface Field {
  section: string;
  key: string;
  label: string;
  help: string;
  kind: Kind;
}
interface Preset {
  name: string;
  command: string;
}
interface Info {
  fields: Field[];
  values: Record<string, Record<string, unknown>>;
  config_path: string;
  presets: Preset[];
  /** Saved styles (`styles/NAME.toml`). */
  styles?: string[];
  warnings: string[];
  version: string;
  /** The launcher's opacity and blur, and Palette's glass when it sets them. */
  look?: Look;
}
interface Look {
  opacity: number;
  blur: number;
  palette: { kind: "solid" | "blurred" | "clear"; opacity: number; blur: number } | null;
  faint: boolean;
}

const READABLE = 0.4;

interface Page {
  id: string;
  name: string;
  sub: string;
  icon: string;
}
const ICON = {
  general: '<path d="M2.5 4.5h7M12.5 4.5h1M2.5 11.5h1M6.5 11.5h7"/><circle cx="11" cy="4.5" r="1.5"/><circle cx="5" cy="11.5" r="1.5"/>',
  output: '<path d="M8 2.5v7M5 6.5l3 3 3-3M3 11.5v2h10v-2"/>',
  style: '<path d="M2.5 13.5h11M4.5 11V8M8 11V4M11.5 11V6.5"/>',
  launcher: '<rect x="2" y="4" width="12" height="8" rx="2"/><path d="M5 8h3"/>',
  presets: '<path d="M4.5 2.5h7v11L8 11l-3.5 2.5z"/>',
  tryit: '<circle cx="8" cy="8" r="5.5"/><path d="M7 5.8v4.4L10.3 8z"/>',
  help: '<circle cx="8" cy="8" r="5.5"/><path d="M6.4 6.4a1.7 1.7 0 1 1 2.3 1.6c-.5.2-.7.6-.7 1.1M8 11.2v.1"/>',
};
const GROUPS: [string, Page[]][] = [
  ["Settings", [
    { id: "general", name: "General", sub: "Hotkey, data folder and start-up.", icon: ICON.general },
    { id: "output", name: "Saving", sub: "Where plots are saved and in what format.", icon: ICON.output },
    { id: "style", name: "Plot look", sub: "How new plots look unless a command says otherwise.", icon: ICON.style },
    { id: "launcher", name: "Launcher", sub: "How the launcher opens, looks and helps.", icon: ICON.launcher },
  ]],
  ["Library", [
    { id: "presets", name: "Presets & styles", sub: "Looks and whole commands kept from a preview.", icon: ICON.presets },
  ]],
  ["Learn", [
    { id: "tryit", name: "Try it", sub: "Short lessons on the built-in sample data.", icon: ICON.tryit },
    { id: "help", name: "Help", sub: "Every feature and option, with its own search.", icon: ICON.help },
  ]],
];
const PAGES = GROUPS.flatMap(([, p]) => p);
const pageName = (id: string) => PAGES.find((p) => p.id === id)?.name ?? id;

const CARDS: Record<string, [string, string[]][]> = {
  general: [
    ["Opening EasyPlots", ["hotkey", "launch_at_login"]],
    ["Finding files", ["data_dir", "search_whole_disk", "json_files"]],
  ],
  output: [
    ["Where", ["dir", "paste_dir", "name", "after_save"]],
    ["Format", ["format", "copy_format", "dpi", "size"]],
  ],
  style: [["Defaults for new plots", ["theme", "font", "font_size", "line_width", "grid", "legend"]]],
  launcher: [
    ["Behaviour", ["mode", "hints", "live_preview", "advice", "history_size"]],
    ["Look", ["theme", "opacity", "blur", "font", "font_size"]],
    ["Window", ["size", "preview_size"]],
  ],
};

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const tabs = $<HTMLElement>("tabs");
const form = $<HTMLElement>("form");
const search = $<HTMLInputElement>("search");
let info: Info | null = null;
let tab = "general";

function el<K extends keyof HTMLElementTagNameMap>(tag: K, props: Record<string, unknown> = {}, ...kids: (Node | string)[]): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  Object.assign(e, props);
  e.append(...kids);
  return e;
}
const svg = (paths: string) => {
  const s = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  s.setAttribute("viewBox", "0 0 16 16");
  s.setAttribute("class", "icon row-icon");
  s.setAttribute("aria-hidden", "true");
  s.innerHTML = paths;
  return s;
};
const kbd = (text: string) => el("span", { className: "kbd", textContent: text });

let dragging = false;
document.addEventListener("pointerdown", (e) => (dragging = (e.target as HTMLInputElement).type === "range"));
document.addEventListener("pointerup", () => (dragging = false));

async function load() {
  const next = await invoke<Info>("settings_info");
  const shown = (i: Info | null) => JSON.stringify(i && [i.values, i.presets, i.styles, i.warnings, i.look]);
  const changed = shown(next) !== shown(info);
  info = next;
  $<HTMLSpanElement>("version").textContent = info.version;
  $<HTMLElement>("config-path").textContent = info.config_path;
  $<HTMLElement>("config-line").title = info.config_path;
  if (changed && !dragging) draw();
}

function go(id: string) {
  tab = id;
  if (search.value) search.value = "";
  draw();
  form.scrollTop = 0;
}

function drawNav() {
  const items: Node[] = [];
  let n = 0;
  for (const [group, pages] of GROUPS) {
    items.push(el("div", { className: "group-label", textContent: group }));
    for (const p of pages) {
      n += 1;
      const b = el("button", { type: "button", className: "row", title: `${p.name} (⌘${n})` });
      b.dataset.page = p.id;
      b.setAttribute("aria-selected", String(p.id === tab && !search.value));
      if (p.id === tab) b.setAttribute("aria-current", "page");
      b.append(svg(p.icon), el("span", { className: "row-title label", textContent: p.name }), el("span", { className: "row-meta kbd-hint" }, kbd(`⌘${n}`)));
      b.onclick = () => go(p.id);
      items.push(b);
    }
  }
  tabs.replaceChildren(...items);
}

function draw() {
  if (!info) return;
  drawNav();
  const q = search.value.trim();
  const page = PAGES.find((p) => p.id === tab)!;
  $<HTMLElement>("page-title").textContent = q ? "Search" : page.name;
  const rows: Node[] = [];
  if (q) {
    rows.push(...results(q));
    $<HTMLElement>("page-sub").textContent = "";
    form.replaceChildren(...rows);
    return;
  }
  $<HTMLElement>("page-sub").textContent = page.sub;
  if (tab === "general" && info.warnings.length) {
    rows.push(el("div", { className: "callout warning", role: "status", textContent: info.warnings.join(" · ") }));
  }
  if (tab === "launcher" && info.look?.palette) rows.push(paletteBanner(info.look.palette));
  if (tab === "help") rows.push(helpView());
  else if (tab === "tryit") rows.push(tryItView());
  else if (tab === "presets") rows.push(presets());
  else rows.push(...cards(tab));
  if (tab === "general") rows.push(...moreCard());
  form.replaceChildren(...rows);
}

function card(title: string, kids: Node[]): Node[] {
  return [el("div", { className: "card-title", textContent: title }), el("div", { className: "card" }, ...kids)];
}

function cards(section: string): Node[] {
  const fields = info!.fields.filter((f) => f.section === section);
  const plan = CARDS[section] ?? [];
  const listed = new Set(plan.flatMap(([, keys]) => keys));
  const out: Node[] = [];
  for (const [title, keys] of plan) {
    const here = keys.map((k) => fields.find((f) => f.key === k)).filter((f): f is Field => !!f);
    if (here.length) out.push(...card(title, here.map(row)));
  }
  const rest = fields.filter((f) => !listed.has(f.key));
  if (rest.length) out.push(...card(plan.length ? "More" : pageName(section), rest.map(row)));
  return out;
}

function moreCard(): Node[] {
  const nav = (title: string, help: string, value: string, go_: () => void) => {
    const r = el(
      "button",
      { type: "button", className: "setting nav" },
      el("span", { className: "setting-text" }, el("span", { className: "setting-title", textContent: title }), el("span", { className: "setting-help", textContent: help })),
      el("span", { className: "setting-control" }, el("span", { className: "nav-value truncate", textContent: value }), el("span", { className: "chevron", textContent: "›" })),
    );
    r.onclick = go_;
    return r;
  };
  const p = info!.presets.length;
  const s = info!.styles?.length ?? 0;
  const count = (n: number, one: string) => `${n} ${one}${n === 1 ? "" : "s"}`;
  return card("More", [
    nav("Presets & styles", "Looks and commands kept with ⌘D and ⌘⇧D.", `${count(p, "preset")}, ${count(s, "style")}`, () => go("presets")),
    nav("Learn with lessons", "Commands on built-in sample data, with pictures.", "Try it", () => go("tryit")),
    nav("config.toml", "Every setting here, as text. Changes made there show here at once.", "Open", () => void invoke("open_config_file")),
  ]);
}

function results(q: string): Node[] {
  const words = q.toLowerCase().split(/\s+/).filter(Boolean);
  const out: Node[] = [];
  let found = 0;
  for (const page of PAGES) {
    const hits = info!.fields.filter((f) => {
      if (f.section !== page.id) return false;
      const text = `${f.label} ${f.help} ${f.section}.${f.key} ${page.name}`.toLowerCase();
      return words.every((w) => text.includes(w));
    });
    found += hits.length;
    if (hits.length) out.push(...card(page.name, hits.map(row)));
  }
  $<HTMLElement>("page-sub").textContent = found ? `${found} setting${found === 1 ? "" : "s"} match “${q}”` : "";
  if (found) return out;
  const open = el("button", { type: "button", className: "btn primary", textContent: "Search Help" });
  open.onclick = () => {
    go("help");
    const box = form.querySelector<HTMLInputElement>(".help-search");
    if (box) {
      box.value = q;
      box.dispatchEvent(new Event("input"));
    }
  };
  return [
    el(
      "div",
      { className: "empty" },
      el("div", {},
        el("div", { className: "empty-title", textContent: `No settings match “${q}”` }),
        el("div", { className: "empty-body", textContent: "Settings cover the app itself. Commands, plot types and options are in Help." }),
        open),
    ),
  ];
}

function paletteBanner(g: NonNullable<Look["palette"]>): HTMLElement {
  const KIND = { solid: "Solid", blurred: "Blurred", clear: "Clear" };
  const through = Math.round((1 - g.opacity) * 100);
  return el(
    "div",
    { className: "callout info palette-banner", role: "status" },
    el("strong", { textContent: `Glass set by Palette: ${KIND[g.kind] ?? g.kind}` }),
    el("span", { textContent: ` · ${through} % see-through${g.kind === "blurred" ? ` · blur ${g.blur}` : ""}. ` }),
    el("span", { textContent: "Change it in Palette → Apps → EasyPlots → Glass, or choose “Yours” there to use the sliders below." }),
  );
}

function faintWarning(opacity: number, byPalette: boolean): string {
  if (opacity >= READABLE) return "";
  const through = Math.round((1 - opacity) * 100);
  return `⚠ ${through} % see-through${byPalette ? " (from Palette)" : ""}: text in the launcher can be hard to read over a busy background. It's allowed; this is only a warning.`;
}


const toasts = $<HTMLElement>("toasts");
let toastTimer = 0;
function toast(what: string, kind: "success" | "danger" = "success") {
  const t = el(
    "div",
    { className: "toast", role: "status" },
    el("span", { className: `dot ${kind}` }),
    el("span", { className: "toast-what truncate", textContent: what }),
    el("span", { className: "t2 toast-hint" }, "Open config.toml ", kbd("⌘O")),
  );
  const hide = () => (toastTimer = window.setTimeout(() => t.remove(), 4000));
  t.onmouseenter = () => clearTimeout(toastTimer);
  t.onmouseleave = hide;
  toasts.replaceChildren(t);
  clearTimeout(toastTimer);
  hide();
}

function row(f: Field): HTMLElement {
  const glass = f.section === "launcher" && (f.key === "opacity" || f.key === "blur") ? info!.look?.palette : null;
  const value = glass ? (f.key === "opacity" ? glass.opacity : glass.blur) : info!.values[f.section]?.[f.key];
  const warn = el("div", { className: "help warn-line" });
  const showWarn = (v: number) => {
    warn.textContent = f.section === "launcher" && f.key === "opacity" ? faintWarning(v, !!glass) : "";
    warn.hidden = !warn.textContent;
  };
  showWarn(Number(value));
  const error = el("div", { className: "help error", role: "alert" });
  error.hidden = true;
  const control = el("div", { className: "setting-control" });
  const invalid = (bad: boolean) => {
    for (const i of control.querySelectorAll("input, select")) {
      if (bad) i.setAttribute("aria-invalid", "true");
      else i.removeAttribute("aria-invalid");
    }
  };
  const send = async (v: unknown) => {
    try {
      info!.values = await invoke("set_setting", { section: f.section, key: f.key, value: v });
      error.hidden = true;
      invalid(false);
      toast(`Saved ${f.label.toLowerCase()}`);
    } catch (e) {
      error.textContent = String(e);
      error.hidden = false;
      invalid(true);
    }
  };
  const id = `${f.section}-${f.key}`;
  const k = f.kind;
  const menu = (s: HTMLSelectElement) => el("span", { className: "select" }, s);
  if (k.type === "bool") {
    const c = el("input", { type: "checkbox", id, className: "switch", checked: value === true });
    c.setAttribute("role", "switch");
    c.onchange = () => void send(c.checked);
    control.append(c);
  } else if (k.type === "choice") {
    const s = el("select", { id, className: "field" });
    for (const o of k.options) s.append(el("option", { value: o, textContent: o, selected: o === value }));
    s.onchange = () => void send(s.value);
    control.append(menu(s));
  } else if (k.type === "number" || k.type === "whole") {
    // The range comes before the value: a slider is 0–100 in steps of 1 until told
    // otherwise, and would round 0.9 to 1 (it then looked stuck at the right end).
    const n = el("input", { type: "number", id, className: "field num" });
    n.min = String(k.min);
    n.max = String(k.max);
    n.step = k.type === "number" ? String(k.step) : "1";
    n.value = String(value ?? "");
    n.onchange = () => {
      showWarn(Number(n.value));
      void send(Number(n.value));
    };
    control.append(n);
    if ((k.type === "number" && k.max - k.min <= 2) || (k.type === "whole" && k.max - k.min <= 100)) {
      const r = el("input", { type: "range", className: "slider" });
      r.setAttribute("aria-label", f.label);
      r.min = n.min;
      r.max = n.max;
      r.step = n.step;
      r.value = n.value;
      let timer = 0;
      r.oninput = () => {
        n.value = r.value;
        showWarn(Number(r.value));
        clearTimeout(timer);
        timer = window.setTimeout(() => void send(Number(r.value)), 120);
      };
      n.addEventListener("change", () => (r.value = n.value));
      control.prepend(r);
    }
  } else if (k.type === "hotkey") {
    control.append(hotkeyInput(id, String(value ?? ""), send));
  } else if (k.type === "folder") {
    const t = el("input", { type: "text", id, className: "field path", value: String(value ?? ""), placeholder: "~/folder", title: String(value ?? "") });
    t.onchange = () => void send(t.value);
    const b = el("button", { type: "button", className: "btn", textContent: "Choose…" });
    b.onclick = async () => {
      try {
        const v = await invoke<Info["values"] | null>("pick_folder", { section: f.section, key: f.key });
        if (v) {
          info!.values = v;
          t.value = String(v[f.section][f.key]);
          t.title = t.value;
          toast(`Saved ${f.label.toLowerCase()}`);
        }
      } catch (e) {
        error.textContent = String(e);
        error.hidden = false;
      }
    };
    control.append(t, b);
  } else if (k.type === "suggest" && f.section === "launcher" && f.key === "font") {
    // A real menu: the Mac's web view shows no suggestion list under a text box.
    const s = el("select", { id, className: "field" });
    s.onchange = () => void send(s.value);
    control.append(menu(s));
    void fillFonts(s, k.options, String(value ?? ""));
  } else {
    const t = el("input", { type: "text", id, className: "field", value: String(value ?? ""), placeholder: k.type === "suggest" ? k.options[0] ?? "" : f.label });
    t.onchange = () => void send(t.value);
    control.append(t);
    if (k.type === "suggest") {
      const pick = el("select", { className: "field suggest", title: "Common values" });
      pick.setAttribute("aria-label", `Common values for ${f.label}`);
      pick.append(el("option", { value: "", textContent: "…" }));
      for (const o of k.options) pick.append(el("option", { value: o, textContent: o }));
      pick.onchange = () => {
        if (!pick.value) return;
        t.value = pick.value;
        pick.value = "";
        void send(t.value);
      };
      control.append(pick);
    }
  }
  if (glass) {
    for (const i of control.querySelectorAll("input")) i.disabled = true;
    control.append(el("span", { className: "chip", textContent: "Set by Palette" }));
  }
  const text = el(
    "div",
    { className: "setting-text" },
    el("label", { className: "setting-title", htmlFor: id, textContent: f.label }),
    ...(f.help ? [el("span", { className: "setting-help", textContent: f.help, title: f.help })] : []),
    warn,
    error,
  );
  const r = el("div", { className: "setting" }, text, control);
  r.dataset.key = id;
  return r;
}

let fonts: { name: string; mono: boolean }[] | null = null;

async function fillFonts(menu: HTMLSelectElement, builtIn: string[], current: string) {
  fonts ??= await invoke<{ name: string; mono: boolean }[]>("installed_fonts").catch(() => []);
  const group = (label: string, names: string[]) => {
    const g = el("optgroup");
    g.label = label;
    for (const n of names) g.append(el("option", { value: n, textContent: n }));
    if (names.length) menu.append(g);
  };
  const seen = new Set(builtIn);
  const mono = fonts.filter((f) => f.mono && !seen.has(f.name)).map((f) => f.name);
  const other = fonts.filter((f) => !f.mono && !seen.has(f.name)).map((f) => f.name);
  group("Suggested", builtIn);
  group("Monospaced", mono);
  group("Other fonts", other);
  if (current && ![...builtIn, ...mono, ...other].includes(current)) {
    menu.prepend(el("option", { value: current, textContent: `${current} (not installed)` }));
  }
  menu.value = current;
}

function hotkeyInput(id: string, value: string, send: (v: unknown) => Promise<void>): HTMLInputElement {
  const input = el("input", { type: "text", id, value, readOnly: true, className: "field hotkey" });
  let before = value;
  input.onfocus = () => {
    before = input.value;
    input.value = "press the keys…";
    input.classList.add("recording");
  };
  input.onblur = () => {
    input.classList.remove("recording");
    if (input.value === "press the keys…") input.value = before;
  };
  input.onkeydown = (e) => {
    e.preventDefault();
    if (e.key === "Escape") {
      input.blur();
      return;
    }
    if (["Control", "Alt", "Shift", "Meta"].includes(e.key)) return;
    const mods = [e.ctrlKey && "Ctrl", e.altKey && "Option", e.shiftKey && "Shift", e.metaKey && "Cmd"].filter(Boolean);
    if (!mods.length) {
      input.value = "add Ctrl, Option or Cmd";
      return;
    }
    const key = keyName(e.code);
    if (!key) return;
    input.value = [...mods, key].join("+");
    before = input.value;
    input.blur();
    void send(input.value);
  };
  return input;
}

/** The key's name as the hotkey parser reads it, from its position on the keyboard. */
function keyName(code: string): string | null {
  if (code.startsWith("Key")) return code.slice(3);
  if (code.startsWith("Digit")) return code.slice(5);
  if (/^F\d+$/.test(code)) return code;
  const named: Record<string, string> = {
    Space: "Space", Enter: "Enter", Tab: "Tab", Backspace: "Backspace", Comma: "Comma", Period: "Period",
    Slash: "Slash", Semicolon: "Semicolon", Quote: "Quote", BracketLeft: "BracketLeft",
    BracketRight: "BracketRight", Backslash: "Backslash", Minus: "Minus", Equal: "Equal",
    Backquote: "Backquote", ArrowUp: "ArrowUp", ArrowDown: "ArrowDown", ArrowLeft: "ArrowLeft", ArrowRight: "ArrowRight",
  };
  return named[code] ?? null;
}


function presets(): HTMLElement {
  const item = (name: string, code: string, del: () => Promise<void>) => {
    const b = el("button", { type: "button", className: "btn sm ghost delete", textContent: "Delete" });
    b.setAttribute("aria-label", `Delete ${name}`);
    b.onclick = () => void del();
    return el(
      "div",
      { className: "setting" },
      el("div", { className: "setting-text" }, el("span", { className: "setting-title name", textContent: name }), el("code", { className: "setting-help mono truncate", textContent: code, title: code })),
      el("div", { className: "setting-control" }, b),
    );
  };
  const empty = (title: string, body: string) =>
    el("div", { className: "empty small" }, el("div", {}, el("div", { className: "empty-title", textContent: title }), el("div", { className: "empty-body", textContent: body })));
  const styles = (info!.styles ?? []).map((name) =>
    item(name, `--style=${name}`, async () => {
      info!.styles = await invoke<string[]>("delete_style", { name });
      draw();
      toast(`Deleted style ${name}`, "danger");
    }),
  );
  const list = info!.presets.map((p) =>
    item(p.name, p.command, async () => {
      info!.presets = await invoke<Preset[]>("delete_preset", { name: p.name });
      draw();
      toast(`Deleted preset ${p.name}`, "danger");
    }),
  );
  return el(
    "div",
    { className: "presets" },
    el("div", { className: "card-title", textContent: "Styles" }),
    el("p", { className: "card-intro", textContent: "A style is a look: theme, font, size, colours, line styles, markers, legend, grid, log axes and tick steps, without any data. Keep one with ⌘D on a preview; use it with any file by picking it after the columns, or by adding --style=NAME. Styles are files in the styles folder next to config.toml." }),
    el("div", { className: "card styles" }, ...(styles.length ? styles : [empty("No styles yet.", "Press ⌘D on a preview to keep its look.")])),
    el("div", { className: "card-title", textContent: "Presets" }),
    el("p", { className: "card-intro", textContent: "A preset is a whole command (columns, labels, title and look) for files with the same columns. Keep one with ⌘⇧D on a preview; use it by picking a file and then the preset, or by typing: preset NAME FILE." }),
    el("div", { className: "card list" }, ...(list.length ? list : [empty("No presets yet.", "Press ⌘⇧D on a preview to keep its whole command.")])),
  );
}


search.addEventListener("input", () => draw());
search.addEventListener("keydown", (e) => {
  if (e.key === "Escape" && search.value) {
    e.stopPropagation();
    search.value = "";
    draw();
  }
});
document.addEventListener("keydown", (e) => {
  if ((e.target as HTMLElement).classList?.contains("hotkey")) return;
  if (!e.metaKey || e.ctrlKey || e.altKey) return;
  const n = Number(e.key);
  if (n >= 1 && n <= PAGES.length) {
    e.preventDefault();
    go(PAGES[n - 1].id);
  } else if (e.key.toLowerCase() === "f" && !e.shiftKey) {
    e.preventDefault();
    search.focus();
    search.select();
  } else if (e.key.toLowerCase() === "o" && !e.shiftKey) {
    e.preventDefault();
    void invoke("open_config_file");
  }
});


interface ThemeInfo {
  dark: UiTheme;
  light: UiTheme;
  look?: Look;
  stamp: number;
}

async function followTheme() {
  const theme = await invoke<ThemeInfo>("current_theme").catch(() => null);
  if (!theme) return;
  if (JSON.stringify(theme.look ?? null) !== JSON.stringify(info?.look ?? null)) void load();
  paint(forAppearance(theme));
}

paint(forAppearance(FALLBACK));
setInterval(() => document.hasFocus() && void followTheme(), 2000);
window.addEventListener("focus", () => void followTheme());
window.matchMedia("(prefers-color-scheme: dark)").addEventListener("change", () => void followTheme());
$<HTMLButtonElement>("open-config").onclick = () => void invoke("open_config_file");
void listen("config-changed", () => {
  void load();
  void followTheme();
});
void followTheme();
void load();
