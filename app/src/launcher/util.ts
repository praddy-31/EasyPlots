export function escapeHtml(s: string): string {
  return s.replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]!);
}

export function fuzzy<T>(q: string, things: T[], text: (t: T) => string): T[] {
  const needle = q.trim().toLowerCase();
  if (!needle) return things;
  const scored: [T, number][] = [];
  for (const t of things) {
    const hay = text(t).toLowerCase();
    let pos = -1;
    let score = 0;
    let ok = true;
    for (const ch of needle) {
      const next = hay.indexOf(ch, pos + 1);
      if (next < 0) {
        ok = false;
        break;
      }
      score += next - pos - 1;
      pos = next;
    }
    if (ok) scored.push([t, score + (hay.startsWith(needle) ? -100 : 0)]);
  }
  return scored.sort((a, b) => a[1] - b[1]).map(([t]) => t);
}

function distance(a: string, b: string): number {
  const d: number[][] = Array.from({ length: a.length + 1 }, (_, i) =>
    Array.from({ length: b.length + 1 }, (_, j) => (i === 0 ? j : j === 0 ? i : 0)),
  );
  for (let i = 1; i <= a.length; i++) {
    for (let j = 1; j <= b.length; j++) {
      const cost = a[i - 1] === b[j - 1] ? 0 : 1;
      d[i][j] = Math.min(d[i - 1][j] + 1, d[i][j - 1] + 1, d[i - 1][j - 1] + cost);
      if (i > 1 && j > 1 && a[i - 1] === b[j - 2] && a[i - 2] === b[j - 1]) {
        d[i][j] = Math.min(d[i][j], d[i - 2][j - 2] + 1);
      }
    }
  }
  return d[a.length][b.length];
}

export function closest<T>(q: string, things: T[], text: (t: T) => string, limit = 4): T[] {
  const needle = q.trim().toLowerCase();
  if (!needle) return [];
  const allowed = Math.max(2, Math.floor(needle.length / 2));
  return things
    .map((t) => [t, distance(needle, text(t).toLowerCase())] as [T, number])
    .filter(([, d]) => d <= allowed)
    .sort((a, b) => a[1] - b[1])
    .slice(0, limit)
    .map(([t]) => t);
}
