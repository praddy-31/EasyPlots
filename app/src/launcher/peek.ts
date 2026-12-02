import * as api from "./api";
import { escapeHtml } from "./util";

const peek = document.getElementById("peek") as HTMLDivElement;
let peekTimer = 0;
let peekSeq = 0;
let peekFor = "";

function table(t: api.Peek): string {
  const head = t.names.map((n, i) => `<th class="${t.kinds[i]}">${escapeHtml(n)}</th>`).join("");
  const cell = (c: string, i: number) => `<td class="${t.kinds[i]}">${escapeHtml(c)}</td>`;
  const row = (r: string[]) => `<tr>${r.map(cell).join("")}</tr>`;
  const more = t.rows > t.cells.length ? `first ${t.cells.length} of ${t.rows} rows` : `${t.rows} rows`;
  return `<div class="peek-title">${more} · ${t.names.length} columns</div>` +
    `<table><thead><tr>${head}</tr></thead><tbody>${t.cells.map(row).join("")}</tbody></table>`;
}

export function schedulePeek(hit: api.FileHit | undefined) {
  clearTimeout(peekTimer);
  if (!hit || hit.guess) {
    peekSeq++;
    peekFor = "";
    peek.hidden = true;
    return;
  }
  const key = `${hit.file}\u0000${hit.sheet ?? ""}`;
  if (key === peekFor) return;
  peekTimer = window.setTimeout(async () => {
    const seq = ++peekSeq;
    try {
      const t = await api.peekFile(hit.file, hit.sheet);
      if (seq !== peekSeq) return;
      peekFor = key;
      peek.innerHTML = table(t);
      peek.hidden = false;
    } catch {
      if (seq === peekSeq) {
        peekFor = "";
        peek.hidden = true;
      }
    }
  }, 180);
}
