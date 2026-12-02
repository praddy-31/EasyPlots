import * as api from "./api";
import { fuzzy } from "./util";

const GRID_COLUMNS = 3;
const grid = document.getElementById("grid") as HTMLDivElement;
let plots: api.RecentPlot[] = [];
let shownPlots: api.RecentPlot[] = [];
let chosen = 0;
let filter = "";
const thumbs = new Map<string, string>();
let picked: (open: boolean) => void = () => {};

export function onPlotPicked(f: (open: boolean) => void) {
  picked = f;
}

export async function loadPlots() {
  chosen = 0;
  plots = await api.recentPlots().catch(() => []);
}

export const plotCount = () => plots.length;
export const chosenPlot = (): api.RecentPlot | undefined => shownPlots[chosen];

export function filterGrid(text: string) {
  chosen = 0;
  renderGrid(text);
}

function ago(secs: number): string {
  const s = Date.now() / 1000 - secs;
  if (s < 90) return "just now";
  if (s < 3600) return `${Math.round(s / 60)} min ago`;
  if (s < 86400) return `${Math.round(s / 3600)} h ago`;
  return new Date(secs * 1000).toISOString().slice(0, 10);
}

function tile(p: api.RecentPlot, i: number): HTMLDivElement {
  const tile = document.createElement("div");
  tile.className = i === chosen ? "tile selected" : "tile";
  tile.title = p.command;
  const img = document.createElement("img");
  img.alt = "";
  const cached = thumbs.get(p.path);
  if (cached) img.src = cached;
  else {
    void api.plotThumb(p.path).then((src) => {
      thumbs.set(p.path, src);
      img.src = src;
    }).catch(() => img.classList.add("none"));
  }
  const name = document.createElement("div");
  name.className = "name";
  name.textContent = p.name;
  const when = document.createElement("div");
  when.className = "when";
  when.textContent = ago(p.modified);
  tile.append(img, name, when);
  tile.addEventListener("mousedown", (e) => {
    e.preventDefault();
    chosen = i;
    picked(e.metaKey);
  });
  return tile;
}

export function renderGrid(text: string) {
  filter = text;
  shownPlots = fuzzy(text, plots, (p) => `${p.name} ${p.command}`);
  chosen = Math.min(chosen, Math.max(0, shownPlots.length - 1));
  grid.innerHTML = "";
  if (!shownPlots.length) {
    const empty = plots.length ? "No saved plot matches" : "No plots saved yet in your plots folder";
    grid.innerHTML = `<div class="empty">${empty}</div>`;
    return;
  }
  shownPlots.forEach((p, i) => grid.append(tile(p, i)));
  grid.querySelector(".tile.selected")?.scrollIntoView({ block: "nearest" });
}

export function moveInGrid(key: string) {
  const n = shownPlots.length;
  if (!n) return;
  const steps: Record<string, number> = {
    ArrowLeft: -1,
    ArrowRight: 1,
    ArrowUp: -GRID_COLUMNS,
    ArrowDown: GRID_COLUMNS,
  };
  chosen = Math.min(n - 1, Math.max(0, chosen + (steps[key] ?? 0)));
  renderGrid(filter);
}
