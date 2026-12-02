import type * as api from "./api";

export type Mode = "picker" | "command" | "preview" | "saved" | "name" | "browse";
export type Stage = "file" | "type" | "x" | "y" | "group" | "z" | "style";

export interface Item {
  label: string;
  detail?: string;
  value: string | null;
  icon?: string;
  iconColor?: string;
  swatch?: string;
  checked?: boolean;
  note?: boolean;
  range?: [number, number];
  hit?: api.FileHit;
  folder?: string;
}

export interface Layer {
  file: string;
  display: string;
  x: string | null;
  xKind: string | null;
  ys: string[];
  kind: string | null;
  z: string | null;
  table: boolean;
  style: string | null;
}

export const copyLayer = (l: Layer): Layer => ({ ...l, ys: [...l.ys] });
