import { backup, custom, type CustomLauncher } from './api';
import { effectiveEnv, validate, wrapperCommand, type Profile } from './env';
import { links } from './matches';

/** Local data that belongs to the user, not to this device: profiles, game assignments, manual matches, custom launchers. */
const KEYS = ['penguindb.profiles', 'penguindb.assignments', 'penguindb.matches', 'penguindb.gamesRoot'];

interface Snapshot { version: 1; createdAt: string; local: Record<string, string>; customLaunchers: CustomLauncher[] }

function isProfile(value: unknown): value is Profile {
  if (!value || typeof value !== 'object' || Array.isArray(value)) return false;
  const profile = value as Record<string, unknown>;
  return typeof profile.id === 'string'
    && typeof profile.name === 'string'
    && typeof profile.args === 'string'
    && Array.isArray(profile.toggles)
    && profile.toggles.every((toggle) => typeof toggle === 'string')
    && Array.isArray(profile.vars)
    && profile.vars.every((variable) => {
      if (!variable || typeof variable !== 'object' || Array.isArray(variable)) return false;
      const entry = variable as Record<string, unknown>;
      return typeof entry.key === 'string'
        && typeof entry.value === 'string'
        && typeof entry.enabled === 'boolean';
    });
}

function nativeProfileSnapshot(local: Record<string, string>) {
  const rawProfiles = local['penguindb.profiles'];
  const rawAssignments = local['penguindb.assignments'];
  const parsedProfiles: unknown = rawProfiles === undefined ? [] : JSON.parse(rawProfiles);
  if (!Array.isArray(parsedProfiles) || !parsedProfiles.every(isProfile)) {
    throw new Error('Legacy environment profiles are invalid; fix or remove the invalid profile before backing up.');
  }

  const ids = new Set<string>();
  const convertedProfiles = parsedProfiles.map((profile) => {
    if (!/^[A-Za-z0-9_-]{1,64}$/.test(profile.id) || ids.has(profile.id)) {
      throw new Error(`Legacy profile “${profile.name}” has an invalid or duplicate ID.`);
    }
    ids.add(profile.id);
    const errors = validate(profile).filter((issue) => issue.level === 'error');
    if (/[\r\n\0]/.test(profile.args) || errors.length) {
      throw new Error(`Legacy profile “${profile.name || profile.id}” contains settings that cannot be imported natively.`);
    }
    return {
      id: profile.id,
      name: profile.name.trim() || 'Untitled',
      environment: effectiveEnv(profile).map(([key, value]) => `${key}=${value}`).join('\n'),
      wrappers: wrapperCommand(profile),
      arguments: profile.args,
    };
  });

  const parsedAssignments: unknown = rawAssignments === undefined ? {} : JSON.parse(rawAssignments);
  if (!parsedAssignments || typeof parsedAssignments !== 'object' || Array.isArray(parsedAssignments)) {
    throw new Error('Legacy profile assignments are invalid.');
  }
  const assignmentEntries = Object.entries(parsedAssignments);
  if (assignmentEntries.some(([, id]) => typeof id !== 'string')) {
    throw new Error('Legacy profile assignments contain an invalid profile ID.');
  }

  return {
    profiles: convertedProfiles,
    assignments: Object.fromEntries(assignmentEntries),
  };
}

export async function backupNow(): Promise<number> {
  const local: Record<string, string> = {};
  for (const key of KEYS) {
    const value = localStorage.getItem(key);
    if (value !== null) local[key] = value;
  }
  const previous = await backup.get();
  const snapshot: Record<string, unknown> = {
    ...(previous.data ?? {}),
    version: 1,
    createdAt: new Date().toISOString(),
    local,
    customLaunchers: await custom.list(),
  };
  const previousData = previous.data && typeof previous.data === 'object' && !Array.isArray(previous.data)
    ? previous.data as Record<string, unknown>
    : {};
  if (!('nativeProfiles' in previousData)
    && (local['penguindb.profiles'] !== undefined || local['penguindb.assignments'] !== undefined)) {
    snapshot.nativeProfiles = nativeProfileSnapshot(local);
  }
  if (!('nativeMatches' in previousData) && local['penguindb.matches'] !== undefined) {
    snapshot.nativeMatches = links.nativeSnapshot();
  }
  await backup.put(snapshot);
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
