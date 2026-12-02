import type { Layer, Stage } from "./types";

export interface Snap {
  mode: "picker" | "command";
  stage: Stage;
  text: string;
  caret: number;
  layers: Layer[];
  current: Layer | null;
}

let undoStack: Snap[] = [];
let redoStack: Snap[] = [];
let shownSnap: Snap | null = null;
let lastChange = 0;
let restoring = false;
let take: () => Snap | null = () => null;
let putBack: (s: Snap) => Promise<void> = async () => {};

const sameSnap = (a: Snap, b: Snap) =>
  a.mode === b.mode && a.stage === b.stage && a.text === b.text &&
  JSON.stringify([a.layers, a.current]) === JSON.stringify([b.layers, b.current]);

export function connectUndo(snapshot: () => Snap | null, restore: (s: Snap) => Promise<void>) {
  take = snapshot;
  putBack = restore;
}

export function changed(typing: boolean) {
  if (restoring) return;
  const now = take();
  if (!now) return;
  if (shownSnap && !sameSnap(shownSnap, now)) {
    const merge = typing && Date.now() - lastChange < 1000 && undoStack.length > 0;
    if (!merge) undoStack.push(shownSnap);
    if (undoStack.length > 200) undoStack.shift();
    redoStack = [];
  }
  shownSnap = now;
  lastChange = typing ? Date.now() : 0;
}

async function restore(s: Snap) {
  restoring = true;
  try {
    await putBack(s);
  } finally {
    restoring = false;
  }
  shownSnap = take();
  lastChange = 0;
}

export async function undo(redo: boolean) {
  const from = redo ? redoStack : undoStack;
  const to = redo ? undoStack : redoStack;
  const target = from.pop();
  const now = take();
  if (!target || !now) return;
  to.push(now);
  await restore(target);
}

export function clearUndo() {
  undoStack = [];
  redoStack = [];
  shownSnap = null;
}
