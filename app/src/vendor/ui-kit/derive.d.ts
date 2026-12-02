// Types for derive.js (copy next to it in TypeScript projects; this file is part of the kit).
export type StyleName = 'rex' | 'herdr' | 'orca' | 'zed' | 'linear' | 'raycast' | 'calm'
export interface Seed {
  bg: string; fg: string; accent: string
  /** 16 terminal colours; slots 1–4 become danger/success/warning/info */
  ansi?: string[]
  /** named theme colours for status (wins over ansi), e.g. Palette's red/green/yellow/blue */
  status?: Partial<Record<'danger' | 'success' | 'warning' | 'info', string>>
  /** domain states: name → hex or a status name ('danger' | 'success' | 'warning' | 'info') */
  states?: Record<string, string>
}
export interface DeriveOptions {
  mode?: 'dark' | 'light'
  contrast?: number
  density?: 'comfortable' | 'compact'
  layout?: StyleName
  extra?: Record<string, string>
  boostText?: boolean
  fonts?: { ui?: string; mono?: string; reading?: string; readingSize?: number }
  surfaceAlpha?: number
  tabs?: 'pill' | 'flat' | 'underline' | 'segmented'
}
export interface Theme {
  style: StyleName; layout: StyleName; mode: 'dark' | 'light'
  behaviour: { selected: string; primary: string; groupLabel: string; ring: boolean; tabs: 'pill' | 'flat' | 'underline' | 'segmented' }
  colors: Record<string, string>
  sizes: Record<string, number | string>
}
export const STYLES: Record<StyleName, unknown>
export const DEFAULT_SEEDS: Record<StyleName, { dark: Seed; light: Seed }>
export function deriveTheme(style: StyleName, seed: Seed, opts?: DeriveOptions): Theme
export function toCss(theme: Theme, selector?: string): string
export function applyTheme(theme: Theme, el?: HTMLElement): void
export function applyScoped(theme: Theme, selector: string, id?: string): void
export function applyAuto(style: StyleName, seeds: { dark: Seed; light: Seed }, opts?: DeriveOptions): () => void
export function contrastReport(theme: Theme): Record<string, number>
export function oklch(hex: string): { l: number; c: number; h: number }
export function fromOklch(c: { l: number; c: number; h: number }): string
export function contrast(a: string, b: string): number
export function mix(a: string, b: string, t: number): string
export function alpha(hex: string, a: number): string
export function over(hex: string, alpha: number, under: string): string
export function hexToRgb(hex: string): [number, number, number]
export function rgbToHex(rgb: [number, number, number]): string
export function luminance(hex: string): number
