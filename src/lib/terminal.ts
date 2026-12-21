import { copyFileSync, existsSync, readFileSync, writeFileSync } from "node:fs";
import { expand } from "./tools.ts";

/** Family name of the nerd-font tool's files, as Windows Terminal knows it. */
const FACE = "JetBrainsMono Nerd Font";

const SETTINGS = [
  "%LOCALAPPDATA%\\Packages\\Microsoft.WindowsTerminal_8wekyb3d8bbwe\\LocalState\\settings.json",
  "%LOCALAPPDATA%\\Packages\\Microsoft.WindowsTerminalPreview_8wekyb3d8bbwe\\LocalState\\settings.json",
];

/**
 * Make the Nerd Font Windows Terminal's default font, so omp's icons show. A default that is a Nerd Font already,
 * and profiles with their own font, are left alone. Returns the files changed, or null when Windows Terminal has
 * never been opened (no settings file yet).
 */
export function useNerdFontInWindowsTerminal(): string[] | null {
  const files = SETTINGS.map(expand).filter(existsSync);
  if (files.length === 0) return null;
  const changed: string[] = [];
  for (const file of files) {
    const settings = Bun.JSONC.parse(readFileSync(file, "utf8")) as Record<string, any>;
    settings.profiles ??= {};
    if (Array.isArray(settings.profiles)) settings.profiles = { list: settings.profiles };
    const defaults = (settings.profiles.defaults ??= {});
    const font = (defaults.font ??= {});
    if (String(font.face ?? "").includes("Nerd Font")) continue;
    font.face = FACE;
    copyFileSync(file, `${file}.bak`);
    writeFileSync(file, `${JSON.stringify(settings, null, 4)}\n`);
    changed.push(file);
  }
  return changed;
}
