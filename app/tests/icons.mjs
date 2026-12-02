// The launcher's icon font holds only the icons listed in make_ui_fonts.py; any other code point shows as a box.
import { readFileSync } from "node:fs";

const read = (p) => readFileSync(new URL(p, import.meta.url), "utf8");
const block = (text, pattern, what) => {
  const found = pattern.exec(text);
  if (!found) throw new Error(`no ${what}`);
  return found[1];
};
const codePoint = (icon) => `0x${icon.codePointAt(0).toString(16).toUpperCase()}`;

const table = block(read("../src/launcher/main.ts"), /const ICON = \{(.*?)\n\};/s, "ICON table in main.ts");
const fontList = block(read("../../assets/fonts/ui/make_ui_fonts.py"), /\nICONS = \{(.*?)\n\}/s, "ICONS in make_ui_fonts.py");
const inFont = new Set([...fontList.matchAll(/^\s*(0x[0-9A-F]+):/gm)].map((m) => m[1]));
const icons = [...table.matchAll(/^\s*(\w+): "(.*)",$/gm)].map((m) => [m[1], m[2]]);
const entries = table.split("\n").filter((line) => line.trim()).length;

let failures = 0;
const check = (ok, what) => { console.log(`${ok ? "ok  " : "FAIL"} ${what}`); if (!ok) failures++; };
check(icons.length > 0 && icons.length === entries, `every line of the ICON table is read (${icons.length} icons)`);
check(inFont.size > 0, `the font script lists its icons (${inFont.size})`);
const missing = icons.filter(([, icon]) => [...icon].length !== 1 || !inFont.has(codePoint(icon)));
check(!missing.length, `every icon is in the font${missing.map(([name, icon]) => ` · not ${name} ${icon && codePoint(icon)}`).join("")}`);
process.exit(failures ? 1 : 0);
