import { invoke } from '@tauri-apps/api/core';
import type { CurrentSetup, LauncherSetup } from './env';
import { cache } from './cache';
import { settings } from './settings';

export interface GameSummary {
  slug: string;
  title: string;
  igdbId: number | null;
  cover: string | null;
  rating: string | null;
  reportCount: number;
  anticheat: string | null;
}

export interface SearchResult {
  total: number;
  page: number;
  perPage: number;
  pages: number;
  games: GameSummary[];
}

export interface GameDetail extends GameSummary {
  launchers: { type: string; appId: string }[];
  score: number | null;
  summary: string | null;
  storyline: string | null;
  releaseDate: string | null;
  genres: string[];
  themes: string[];
  modes: string[];
  platforms: string[];
  developers: string[];
  publishers: string[];
  engines: string[];
  website: string | null;
  protonTier: string | null;
  protonReports: number | null;
  requirements: { source: string; platforms: Record<string, Record<string, Record<string, string>>> } | null;
  url: string;
}

export type Checks = Record<string, Record<string, { ram: boolean | null; cpu: boolean | null; gpu: boolean | null }>>;

export interface ReportOptions {
  launchers: { value: string; label: string }[];
  runners: { name: string; versions: string[]; recommended: boolean }[];
  survey: Record<'starts' | 'tweaks' | 'impact' | 'performance' | 'issues', Record<string, string>>;
  system: Record<'cpuVendors' | 'gpuVendors' | 'architectures' | 'displayServers', Record<string, string>>;
}

export interface Extras {
  variants: (GameSummary & { kind: string })[];
  mods: (GameSummary & { kind: string })[];
  videos: { url: string; title: string | null; thumbnail: string | null }[];
  screenshots: { url: string; title: string | null }[];
  guides: { title: string; excerpt: string; language: string; category: string; url: string }[];
  articles: { title: string; excerpt: string | null; url: string }[];
}

export interface Report {
  id: string;
  rating: string;
  launcher: string | null;
  runner: string | null;
  notes: string | null;
  launchArgs: string | null;
  distro: string | null;
  [key: string]: unknown;
}

export interface LibraryGame {
  id: string;
  title: string;
  installed: boolean;
  cover: string | null;
  nonsteam: boolean;
  playtime: number;
  lastPlayed: number;
}

export interface LauncherInfo {
  kind: string;
  name: string;
  root: string | null;
  flatpak: boolean;
  games: LibraryGame[];
  error: string | null;
}

export const scanLaunchers = () => invoke<LauncherInfo[]>('scan_launchers');

export type PerformanceTool = 'gamemode' | 'mangohud' | 'gamescope' | 'goverlay' | 'vkbasalt' | 'nvtop' | 'corectrl' | 'lact' | 'protontricks' | 'obsvkcapture';
export type PerformanceManager = 'dnf' | 'apt' | 'pacman';
export type PerformanceAction = 'install' | 'reinstall' | 'update';
export interface PerformanceStatus {
  distro: string;
  manager: PerformanceManager | null;
  tools: { id: PerformanceTool; installed: boolean | null; commandAvailable: boolean | null }[];
}
export const performance = {
  status: () => invoke<PerformanceStatus>('performance_status'),
  plan: (manager: PerformanceManager, action: PerformanceAction, tools: PerformanceTool[]) => invoke<string>('performance_plan', { manager, action, tools }),
  checkUpdates: (manager: PerformanceManager, tools: PerformanceTool[]) => invoke<{ id: PerformanceTool; available: boolean | null }[]>('check_performance_updates', { manager, tools }),
  install: (manager: PerformanceManager, action: PerformanceAction, tools: PerformanceTool[]) => invoke<void>('install_performance_tools', { manager, action, tools }),
};

const fetchJson = <T>(path: string): Promise<T> => invoke<T>('api_get', { base: settings.get().apiUrl, path, token: settings.get().token });

/** Cached for an hour; an expired entry is still served when the server cannot be reached. */
const get = async <T>(path: string, ttl = cache.ttl, canCache = () => true): Promise<T> => {
  if (ttl <= 0) return fetchJson<T>(path);
  const key = `${settings.get().apiUrl}${path}`;
  const hit = cache.read<T>(key, ttl);
  if (hit !== undefined) return hit;
  try {
    const fresh = await fetchJson<T>(path);
    if (canCache()) cache.write(key, fresh);
    return fresh;
  } catch (err) {
    const old = cache.read<T>(key, ttl, true);
    if (old !== undefined) return old;
    throw err;
  }
};
const post = <T>(path: string, body: unknown, token = settings.get().token): Promise<T> => invoke<T>('api_post', { base: settings.get().apiUrl, path, token, body });

export const api = {
  searchGames: (q: string, page = 1, perPage = 24, sort = '') =>
    get<SearchResult>(`/games?q=${encodeURIComponent(q)}&page=${page}&perPage=${perPage}${sort ? `&sort=${sort}` : ''}`),
  extras: (slug: string) => get<Extras>(`/games/${encodeURIComponent(slug)}/extras`),
  reportOptions: () => get<ReportOptions>('/report-options'),
  checkRequirements: (slug: string, system: unknown) => post<{ checks: Checks }>(`/games/${encodeURIComponent(slug)}/requirements-check`, { system }),
  ping: () => get<SearchResult>('/games?perPage=1', 0),
  game: (slug: string) => get<GameDetail>(`/games/${encodeURIComponent(slug)}`),
  lookup: (launcher: string, id: string) =>
    get<{ games: GameSummary[] }>(`/lookup?launcher=${encodeURIComponent(launcher)}&id=${encodeURIComponent(id)}`),
  reports: (slug: string) => get<{ reports: Report[] }>(`/games/${encodeURIComponent(slug)}/reports`),
};

export interface Runner {
  name: string;
  path: string;
  size: number;
  sharedLink: boolean;
}

export interface RunnerDir {
  launcher: string;
  label: string;
  path: string;
  flatpak: boolean;
  installable: boolean;
  kind: 'proton' | 'wine' | 'dxvk' | 'vkd3d' | '';
  runners: Runner[];
}

export interface Release {
  tag: string;
  url: string;
  size: number;
  published: string;
  notes?: string | null;
  notesHtml?: string | null;
}

export interface RunnerProgress {
  tag: string;
  stage: 'download' | 'extract' | 'done' | 'failed';
  downloaded: number;
  total: number;
}

export interface RunnerMigrationPlan {
  groups: { kind: string; name: string; sharedExists: boolean; sharedBlocked: boolean; candidates: { path: string; label: string; flatpak: boolean }[] }[];
  warnings: string[];
}
export interface RunnerMigrationSelection { kind: string; name: string; source: string | null }
export interface RunnerMigrationResult { copied: number; linked: number; warnings: string[]; errors: string[] }
export interface RunnerMigrationProgress { completed: number; total: number }
export interface RunnerUsage { runners: { path: string; games: number; bottles: number; aliasGames: number; aliasFor: string | null }[]; warnings: string[] }
export interface FolderListing { path: string; parent: string | null; folders: string[]; files: string[]; warnings: string[] }

interface RunnerScan { dirs: RunnerDir[]; usage: RunnerUsage | null; error: string }
let runnerScanCache: { value: RunnerScan; expires: number } | null = null;
let runnerScanGeneration = 0;
let runnerReleaseGeneration = 0;
const clearRunnerScan = () => { runnerScanCache = null; runnerScanGeneration++; };
export const runnerHooks = { changed: () => {} };
const invalidateRunnerScan = <T>(promise: Promise<T>): Promise<T> => promise.then((value) => { runnerHooks.changed(); return value; }).finally(clearRunnerScan);

export const runners = {
  list: () => invoke<RunnerDir[]>('list_runners'),
  usage: () => invoke<RunnerUsage>('runner_usage'),
  scan: async (): Promise<RunnerScan> => {
    if (runnerScanCache && runnerScanCache.expires > Date.now()) return runnerScanCache.value;
    const generation = runnerScanGeneration;
    const [dirs, usage] = await Promise.all([
      runners.list(),
      runners.usage().then((result) => ({ result, error: '' }), (err: unknown) => ({ result: null, error: String(err) })),
    ]);
    const value = { dirs, usage: usage.result, error: usage.error };
    if (usage.result && generation === runnerScanGeneration) {
      runnerScanCache = { value, expires: Date.now() + 5 * 60 * 1000 };
    }
    return value;
  },
  clearScanCache: clearRunnerScan,
  migrationPlan: () => invoke<RunnerMigrationPlan>('scan_runner_migration'),
  migrate: (selections: RunnerMigrationSelection[], allowFlatpak: boolean) => invalidateRunnerScan(invoke<RunnerMigrationResult>('migrate_runners', { selections, allowFlatpak })),
  separate: () => invalidateRunnerScan(invoke<RunnerMigrationResult>('separate_shared_runners')),
  storagePath: () => invoke<string>('runner_storage_path'),
  browseFolders: (path?: string, includeFiles = false) => invoke<FolderListing>('browse_runner_folders', { path, includeFiles }),
  createFolder: (parent: string, name: string) => invoke<string>('create_runner_folder', { parent, name }),
  changeStorage: (path: string, moveContents: boolean, allowFlatpak: boolean) => invalidateRunnerScan(invoke<{ path: string; backup: string | null }>('change_runner_storage', { path, moveContents, allowFlatpak })),
  releases: async (source = 'ge-proton') => {
    const generation = runnerReleaseGeneration;
    return (await get<{ releases: Release[]; stale: boolean }>(`/runners/${source}`, cache.ttl, () => generation === runnerReleaseGeneration)).releases;
  },
  clearReleaseCache: () => { runnerReleaseGeneration++; cache.forget('/runners/'); },
  install: (source: string, tag: string, url: string, target: string, share: boolean, allowFlatpak: boolean) =>
    invalidateRunnerScan(invoke<{ linked: number; warnings: string[] }>('install_runner', { source, tag, url, target, share, allowFlatpak })),
  inspect: (source: string, tag: string, url: string, target: string, name: string, reinstall: boolean) =>
    invalidateRunnerScan(invoke<{ matches: boolean; detail: string; backup: string | null }>('inspect_runner', { source, tag, url, target, name, reinstall })),
  remove: (path: string) => invalidateRunnerScan(invoke<void>('remove_runner', { path })),
};

export interface SteamStatus {
  installed: boolean;
  running: boolean;
  flatpak: boolean;
  manualCloseRequired: boolean;
}

export const apply = {
  steamStatus: () => invoke<SteamStatus>('steam_status'),
  steam: (changes: { appid: string; options?: string; tool?: string }[], restart: boolean, steamClosed = false) =>
    invoke<string>('apply_steam', { changes, restart, steamClosed }),
  lutris: (id: string, setup: LauncherSetup) => invoke<string>('apply_lutris', { setup: { id, ...setup } }),
  setLutrisRunner: (id: string, runner: string) => invoke<string>('set_lutris_runner', { id, runner }),
  setHeroicRunner: (id: string, dir: string, proton: boolean) => invoke<string>('set_heroic_runner', { id, dir, proton }),
  readSetup: (launcher: string, id: string) => invoke<CurrentSetup>('read_setup', { launcher, id }),
  launch: (launcher: string, id: string, nonsteam: boolean) => invoke<void>('launch_game', { launcher, id, nonsteam }),
  stopFlatpakSteam: () => invoke<void>('stop_flatpak_steam'),
  heroic: (id: string, setup: LauncherSetup) => invoke<string>('apply_heroic', { setup: { id, ...setup } }),
  custom: (launcher: string, id: string, setup: LauncherSetup) => invoke<string>('apply_custom', { launcher, setup: { id, ...setup } }),
  /** Writes env, wrappers and arguments into Lutris, Heroic or a custom launcher. */
  setup: (kind: string, id: string, setup: LauncherSetup) => (kind === 'lutris' ? apply.lutris(id, setup) : kind.startsWith(CUSTOM_PREFIX) ? apply.custom(kind, id, setup) : apply.heroic(id, setup)),
};

export const CUSTOM_PREFIX = 'custom-';
export const isCustom = (kind: string): boolean => kind.startsWith(CUSTOM_PREFIX);

export interface CustomGame { id: string; title: string; command: string; cwd: string; cover: string; env: [string, string][]; wrappers: string[]; args: string }
export interface CustomLauncher { id: string; name: string; games: CustomGame[] }

export const custom = {
  list: () => invoke<CustomLauncher[]>('custom_list'),
  save: (launcher: CustomLauncher) => invoke<void>('custom_save', { launcher }),
  remove: (id: string) => invoke<void>('custom_delete', { id }),
};

export interface SystemInfo {
  distro: string; kernel: string; cpu: string; cpuVendor: string; gpuModel: string; gpuVendor: string;
  driverVersion: string; desktop: string; displayServer: string; architecture: string; ramGb: number;
  /** Equipment keyed like the website's Equipment fields; only what could be detected. */
  gear?: Record<string, string>;
}

export const system = {
  info: () => invoke<SystemInfo>('system_info'),
  isFlatpak: () => invoke<boolean>('is_flatpak'),
  isCoprBuild: () => invoke<boolean>('is_copr_build'),
  openUrl: (url: string) => invoke<void>('open_url', { url }),
};

export interface AvatarInfo { type: string; url: string | null; body: string; bg: string; accessory: number }

export interface SavedSystem { id: string; name: string; kind: string; default: boolean; specs: Partial<SystemInfo>; gear?: Record<string, string> }

const splitGear = (specs: Partial<SystemInfo>): { specs: Partial<SystemInfo>; gear: Record<string, string> } => {
  const { gear, ...rest } = specs;
  return { specs: rest, gear: gear ?? {} };
};

export const mySystems = {
  list: () => get<{ systems: SavedSystem[] }>('/me/systems', 0),
  save: (name: string, kind: string, specs: Partial<SystemInfo>) => post<{ id: string; name: string }>('/me/systems', { name, kind, ...splitGear(specs) }),
  update: (id: string, name: string, kind: string, specs: Partial<SystemInfo>) =>
    invoke<unknown>('api_put', { base: settings.get().apiUrl, path: `/me/systems/${encodeURIComponent(id)}`, token: settings.get().token, body: { name, kind, ...splitGear(specs) } }),
  makeDefault: (id: string) => post<unknown>(`/me/systems/${encodeURIComponent(id)}/default`, {}),
  remove: (id: string) => invoke<unknown>('api_delete', { base: settings.get().apiUrl, path: `/me/systems/${encodeURIComponent(id)}`, token: settings.get().token }),
};

export interface AppBackup { data: Record<string, unknown> | null; updatedAt: number | null }

/** Copy of the app's local data kept on the signed-in website account. */
export const myRunners = {
  put: (list: { runner: string; version: string }[]) =>
    invoke<unknown>('api_put', { base: settings.get().apiUrl, path: '/me/runners', token: settings.get().token, body: { runners: list } }),
};

export const backup = {
  get: () => get<AppBackup>('/me/backup', 0),
  put: (data: Record<string, unknown>) =>
    invoke<unknown>('api_put', { base: settings.get().apiUrl, path: '/me/backup', token: settings.get().token, body: { data } }),
  remove: () => invoke<unknown>('api_delete', { base: settings.get().apiUrl, path: '/me/backup', token: settings.get().token }),
};

export const feedback = {
  send: (type: 'bug' | 'other', message: string) => post<{ ok: boolean }>('/me/issues', { type, message }),
};

export const reports = {
  submit: async (slug: string, body: unknown) => {
    const r = await post<{ id: string }>(`/games/${encodeURIComponent(slug)}/reports`, body);
    cache.forget(`/games/${encodeURIComponent(slug)}`);
    return r;
  },
};

export const library = {
  /** Sends the games found on this computer to the signed-in account. */
  sync: (provider: string, items: { ref: string; title: string; minutes?: number; lastPlayed?: number }[]) =>
    invoke<{ added?: number; updated?: number }>('api_put', { base: settings.get().apiUrl, path: '/me/library', token: settings.get().token, body: { provider, items, replace: false } }),
};

export const auth = {
  login: (email: string, password: string, totp?: string) =>
    post<{ token: string; user: { id: string; name: string } }>('/auth/login', { email, password, totp: totp || undefined, device: 'PenguinDB Desktop' }, ''),
  logout: () => post<unknown>('/auth/logout', {}),
  me: () => get<{ id: string; username: string; libraryCounts?: Record<string, number>; avatar?: AvatarInfo }>('/me', 0),
};

export interface InstallRequest { installer: string; runnerDir: string; proton: boolean; folder: string; env: [string, string][] }
export interface InstallPlan { runnerCommand: string; env: [string, string][]; driveC: string; folder: string }

export const installer = {
  tool: (env: [string, string][], tool: 'winecfg' | 'wineboot' | 'winetricks', verbs: string[] = []) => invoke<number | null>('prefix_tool', { env, tool, verbs }),
  run: (request: InstallRequest) => invoke<{ plan: InstallPlan; exitCode: number | null }>('run_installer', { request }),
};
