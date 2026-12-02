import { applyTheme, deriveTheme, type Seed, type Theme } from "../vendor/ui-kit/derive.js";

/** A theme as the Rust side sends it: Palette's key names. */
export interface UiTheme {
  mode: "light" | "dark";
  colors: Record<string, string>;
}

/** Until the Rust side answers (or without it): the built-in `auto` pair, as in ui_theme.rs. */
export const FALLBACK: { dark: UiTheme; light: UiTheme } = {
  dark: {
    mode: "dark",
    colors: {
      background: "#1e1e2e", foreground: "#cdd6f4", accent: "#89b4fa", red: "#f38ba8", green: "#a6e3a1",
      yellow: "#f9e2af", blue: "#89b4fa", cyan: "#94e2d5", magenta: "#f5c2e7",
    },
  },
  light: {
    mode: "light",
    colors: {
      background: "#faf4ed", foreground: "#443e64", accent: "#56949f", red: "#b4637a", green: "#286983",
      yellow: "#ea9d34", blue: "#56949f", cyan: "#d7827e", magenta: "#907aa9",
    },
  },
};

const PAPER = "#ffffff";

/** The kit's tokens for one Palette-keyed theme: Rex colours with Orca's layout (sizes, selected rows,
 *  UPPERCASE groups). Palette's red/green/yellow/blue become the status colours; the kit keeps each one
 *  that reads at 4.5 : 1 on every surface and only relights (same hue) those that don't. The command
 *  map's level colours and the paper white go in as extra tokens. */
export function derive(t: UiTheme): Theme {
  const c = t.colors;
  const seed: Seed = {
    bg: c.background, fg: c.foreground, accent: c.accent ?? c.blue ?? c.foreground,
    status: { danger: c.red, success: c.green, warning: c.yellow, info: c.blue },
  };
  const pick = (k: string) => c[k] ?? c.accent ?? c.foreground;
  return deriveTheme("rex", seed, {
    mode: t.mode === "light" ? "light" : "dark",
    layout: "orca",
    extra: { l1: pick("magenta"), l2: pick("blue"), l3: pick("green"), l4: pick("yellow"), flag: pick("cyan"), paper: PAPER },
  });
}

let shown = "";

/** Paint the window with this theme (does nothing if it is already shown). The kit applies tokens as a
 *  constructable stylesheet, which a Content Security Policy nonce can't block (a <style> made by script can). */
export function paint(t: UiTheme): void {
  const key = JSON.stringify(t);
  if (key === shown) return;
  shown = key;
  applyTheme(derive(t));
}

export function forAppearance(pair: { dark: UiTheme; light: UiTheme }): UiTheme {
  return window.matchMedia("(prefers-color-scheme: dark)").matches ? pair.dark : pair.light;
}
