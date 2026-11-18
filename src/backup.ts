import { backup, custom, type CustomLauncher } from './api';

/** Local data that belongs to the user, not to this device: profiles, game assignments, manual matches, custom launchers. */
const KEYS = ['penguindb.profiles', 'penguindb.assignments', 'penguindb.matches', 'penguindb.gamesRoot'];

interface Snapshot { version: 1; createdAt: string; local: Record<string, string>; customLaunchers: CustomLauncher[] }

export async function backupNow(): Promise<number> {
  const local: Record<string, string> = {};
  for (const key of KEYS) {
    const value = localStorage.getItem(key);
    if (value !== null) local[key] = value;
  }
  const snapshot: Snapshot = { version: 1, createdAt: new Date().toISOString(), local, customLaunchers: await custom.list() };
  await backup.put(snapshot as unknown as Record<string, unknown>);
  return Date.now();
}

/** Returns false when the account has no backup. Custom launchers with the same id are replaced, others are kept. */
export async function restoreBackup(): Promise<boolean> {
  const { data } = await backup.get();
  const snapshot = data as Partial<Snapshot> | null;
  if (!snapshot || snapshot.version !== 1) return false;
  for (const key of KEYS) {
    const value = snapshot.local?.[key];
    if (typeof value === 'string') localStorage.setItem(key, value);
  }
  for (const launcher of snapshot.customLaunchers ?? []) await custom.save(launcher);
  return true;
}
