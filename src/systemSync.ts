import { mySystems, system, type SystemInfo } from './api';
import { settings } from './settings';
import { toast } from './ui';

const empty = (v: unknown): boolean => v === '' || v === 0 || v === null || v === undefined;

/** Updates the saved system chosen for synchronisation with the hardware detected on this computer. */
export async function syncSystem(): Promise<void> {
  const s = settings.get();
  if (!s.token || !s.syncSystemId) return;
  try {
    const [info, { systems }] = await Promise.all([system.info(), mySystems.list()]);
    const saved = systems.find((x) => x.id === s.syncSystemId);
    if (!saved) {
      settings.save({ ...s, syncSystemId: '' });
      return;
    }
    const specs: Record<string, unknown> = { ...saved.specs };
    let changed = false;
    for (const key of Object.keys(info) as (keyof SystemInfo)[]) {
      if (key === 'gear' || empty(info[key]) || String(specs[key] ?? '') === String(info[key])) continue;
      specs[key] = info[key];
      changed = true;
    }
    // Equipment is only pre-filled: whatever the user typed on the website stays.
    const gear: Record<string, string> = { ...(saved.gear ?? {}) };
    for (const [key, value] of Object.entries(info.gear ?? {})) {
      if (value && !gear[key]) {
        gear[key] = value;
        changed = true;
      }
    }
    if (!changed) return;
    await mySystems.update(saved.id, saved.name, saved.kind, { ...(specs as Partial<SystemInfo>), gear });
    toast(`System “${saved.name}” updated from this computer.`);
  } catch {
    // offline or signed out: try again on the next start
  }
}
