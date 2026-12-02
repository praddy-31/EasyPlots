import * as api from "./api";
import { escapeHtml } from "./util";

export type NamingKind = "style" | "preset";

let namingFrom = "";
let namingKind: NamingKind = "style";

export function startNaming(kind: NamingKind, command: string) {
  namingFrom = command;
  namingKind = kind;
}

export const namedCommand = () => namingFrom;

export async function keepName(name: string, info: api.LauncherInfo | null): Promise<string> {
  if (namingKind === "style") {
    await api.saveStyle(name);
    if (info && !info.styles.includes(name)) info.styles = [...info.styles, name].sort();
    const shown = escapeHtml(name);
    return `kept the look as style “${shown}”: --style=${shown}, or pick it after the columns`;
  }
  await api.savePreset(name);
  if (info) info.presets = [...info.presets.filter((p) => p.name !== name), { name, command: namingFrom }];
  return `kept as preset “${escapeHtml(name)}”: the same plot for files with the same columns`;
}
