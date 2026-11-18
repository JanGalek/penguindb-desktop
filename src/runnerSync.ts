import { myRunners, runnerHooks, runners } from './api';
import { settings } from './settings';

// Folder name pattern (the prefix is dropped from the version) and the runner name used on the website.
const SOURCES: [RegExp, string][] = [
  [/^ge-proton[-_ ]?/i, 'GE-Proton'],
  [/^proton-?cachyos[-_ ]?/i, 'Proton-CachyOS'],
  [/^umu-proton[-_ ]?/i, 'UMU-Proton'],
  [/^proton-?sarek[-_ ]?/i, 'Proton-Sarek'],
  [/^wine-ge[-_ ]?(?:custom[-_ ]?)?/i, 'Wine-GE'],
  [/^lutris[-_ ]?/i, 'Wine-Lutris'],
  [/^(?=wine-\d)wine-/i, 'Wine'],
  [/^soda[-_ ]?/i, 'Wine-Bottles'],
  [/^dxvk[-_ ]?/i, 'DXVK'],
  [/^vkd3d-proton[-_ ]?/i, 'VKD3D-Proton'],
];

/** Maps an installed runner folder name to the runner and version shown in "My runners" on the website. */
function toPreset(name: string): { runner: string; version: string } | null {
  for (const [pattern, label] of SOURCES) {
    if (!pattern.test(name)) continue;
    const version = name.replace(pattern, '').trim().slice(0, 50);
    return version ? { runner: label, version } : null;
  }
  return null;
}

let timer: number | undefined;

/** Writes the runners installed on this computer into the website's "My runners" presets. */
export async function syncRunners(): Promise<void> {
  const s = settings.get();
  if (!s.token || !s.syncRunners) return;
  try {
    const dirs = await runners.list();
    const seen = new Set<string>();
    const list: { runner: string; version: string }[] = [];
    for (const dir of dirs) {
      for (const r of dir.runners) {
        const preset = toPreset(r.name);
        if (preset && !seen.has(`${preset.runner} ${preset.version}`)) {
          seen.add(`${preset.runner} ${preset.version}`);
          list.push(preset);
        }
      }
    }
    list.sort((a, b) => b.version.localeCompare(a.version, undefined, { numeric: true }));
    await myRunners.put(list);
  } catch {
    // offline or signed out: try again on the next start or change
  }
}

export function initRunnerSync(): void {
  runnerHooks.changed = () => {
    window.clearTimeout(timer);
    timer = window.setTimeout(() => void syncRunners(), 1500);
  };
  void syncRunners();
}
