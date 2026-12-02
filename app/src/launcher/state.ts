import * as api from "./api";
import { copyLayer, type Item, type Layer, type Mode, type Stage } from "./types";

export interface LauncherState {
  mode: Mode;
  stage: Stage;
  layers: Layer[];
  current: Layer | null;
  items: Item[];
  selected: number;
}

export const state: LauncherState = {
  mode: "picker",
  stage: "file",
  layers: [],
  current: null,
  items: [],
  selected: 0,
};

export const NO_GROUPS = "\u0000none";
export const NO_STYLE = "\u0000nostyle";
export const WHOLE_TABLE = "\u0000table";

let overlayFiles: string[] = [];

export function enterMode(mode: Mode, stage?: Stage) {
  state.mode = mode;
  if (stage) state.stage = stage;
}

export function clearPick() {
  state.stage = "file";
  state.layers = [];
  state.current = null;
  state.items = [];
  overlayFiles = [];
}

export function overlayLater(files: string[]) {
  overlayFiles = files;
}

export function startLayer(file: string, display: string) {
  state.current = { file, display, x: null, xKind: null, ys: [], kind: null, z: null, table: false, style: null };
}

export function dropLayer() {
  state.current = null;
}

export function applyChoice(l: Layer, s: Stage, value: string | null, columns: api.ColumnInfo[]) {
  if (s === "type") l.kind = value;
  else if (s === "x" && value === WHOLE_TABLE) l.table = true;
  else if (s === "x") {
    l.x = value;
    l.xKind = columns.find((c) => c.insert === value)?.kind ?? null;
  } else if (s === "y" && !l.ys.length && value) l.ys = [value];
  else if (s === "group") l.x = value === NO_GROUPS ? null : value;
  else if (s === "z") l.z = value;
  else if (s === "style") l.style = value === NO_STYLE ? null : value;
}

export function toggleY(value: string) {
  const ys = state.current?.ys;
  if (!ys) return;
  const at = ys.indexOf(value);
  if (at >= 0) ys.splice(at, 1);
  else ys.push(value);
}

export function withOverlays(l: Layer): Layer[] {
  return [l, ...overlayFiles.map((file) => ({ ...copyLayer(l), file, display: file }))];
}

export function finishLayer() {
  const l = state.current;
  if (!l) return;
  state.layers.push(...withOverlays(l));
  overlayFiles = [];
  state.current = null;
}

export function forgetFrom(back: Stage) {
  const l = state.current;
  if (!l) return;
  l.style = null;
  if (back === "file") {
    state.current = null;
  } else if (back === "type") {
    Object.assign(l, { kind: null, x: null, xKind: null, ys: [], z: null, table: false });
  } else if (back === "x") {
    Object.assign(l, { x: null, xKind: null, ys: [], table: false });
  } else if (back === "y") {
    Object.assign(l, { ys: [], z: null });
    if (state.stage === "group") Object.assign(l, { x: null, xKind: null });
  }
}

export function putLayers(layers: Layer[], current: Layer | null) {
  state.layers = layers.map(copyLayer);
  state.current = current && copyLayer(current);
}
