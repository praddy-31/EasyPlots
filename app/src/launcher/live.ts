import * as api from "./api";

const live = document.getElementById("live") as HTMLImageElement;
let liveTimer = 0;
let liveFor = "";
let liveSeq = 0;

export function scheduleLive(on: boolean, text: () => string | null, wait = 150) {
  clearTimeout(liveTimer);
  if (!on) {
    live.hidden = true;
    return;
  }
  const now = text();
  if (!now) {
    hideLive();
    return;
  }
  if (now !== liveFor) live.classList.add("stale");
  liveTimer = window.setTimeout(async () => {
    const command = text();
    if (!command || command === liveFor) return;
    liveFor = command;
    const seq = ++liveSeq;
    try {
      const image = await api.previewThumb(command);
      if (seq !== liveSeq) return;
      live.src = image;
      live.hidden = false;
      live.classList.remove("stale");
    } catch {
      if (seq === liveSeq) live.classList.add("stale");
    }
  }, wait);
}

export function hideLive() {
  clearTimeout(liveTimer);
  liveSeq++;
  liveFor = "";
  live.hidden = true;
  live.removeAttribute("src");
}

export function coverLive() {
  live.hidden = true;
}
