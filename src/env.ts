export interface EnvVar {
  key: string;
  value: string;
  enabled: boolean;
}

export interface Profile {
  id: string;
  name: string;
  toggles: string[];
  vars: EnvVar[];
  args: string;
}

export interface Toggle {
  id: string;
  group: 'Performance' | 'Overlay' | 'Proton' | 'Graphics';
  label: string;
  description: string;
  env?: Record<string, string>;
  wrapper?: string;
  conflicts?: string[];
}

export interface Issue {
  level: 'error' | 'warning';
  text: string;
}

export const TOGGLES: Toggle[] = [
  { id: 'gamemode', group: 'Performance', label: 'GameMode', description: 'Runs the game through gamemoderun (CPU governor and scheduler tweaks).', wrapper: 'gamemoderun' },
  { id: 'glthread', group: 'Performance', label: 'Mesa threaded GL', description: 'Offloads OpenGL calls to a separate thread (Mesa drivers).', env: { mesa_glthread: 'true' } },
  { id: 'nv-threaded', group: 'Performance', label: 'NVIDIA threaded optimizations', description: 'Enables the proprietary driver’s threaded OpenGL path.', env: { __GL_THREADED_OPTIMIZATIONS: '1' } },
  { id: 'shader-cache', group: 'Performance', label: 'Large shader cache', description: 'Raises the NVIDIA shader disk cache limit to avoid stutter after cache eviction.', env: { __GL_SHADER_DISK_CACHE_SIZE: '10737418240', __GL_SHADER_DISK_CACHE_SKIP_CLEANUP: '1' } },
  { id: 'mangohud', group: 'Overlay', label: 'MangoHud', description: 'Shows an FPS and frame time overlay.', wrapper: 'mangohud' },
  { id: 'dxvk-hud', group: 'Overlay', label: 'DXVK HUD', description: 'Shows DXVK’s built-in FPS and GPU load overlay.', env: { DXVK_HUD: 'fps,gpuload' } },
  { id: 'gamescope', group: 'Overlay', label: 'Gamescope', description: 'Runs the game inside a gamescope session (fullscreen).', wrapper: 'gamescope -f --' },
  { id: 'wayland', group: 'Proton', label: 'Native Wayland', description: 'Uses Proton’s experimental Wayland driver instead of XWayland.', env: { PROTON_ENABLE_WAYLAND: '1' } },
  { id: 'ntsync', group: 'Proton', label: 'NTSync', description: 'Uses the kernel NTSync driver for synchronisation (needs kernel 6.14+).', env: { PROTON_USE_NTSYNC: '1' }, conflicts: ['no-sync'] },
  { id: 'no-sync', group: 'Proton', label: 'Disable esync/fsync', description: 'Fallback for games that hang or crash with the default synchronisation.', env: { PROTON_NO_ESYNC: '1', PROTON_NO_FSYNC: '1' }, conflicts: ['ntsync'] },
  { id: 'nvapi', group: 'Proton', label: 'NVAPI (DLSS)', description: 'Exposes NVAPI so DLSS and NVIDIA-only options work.', env: { PROTON_ENABLE_NVAPI: '1' } },
  { id: 'hdr', group: 'Proton', label: 'HDR', description: 'Enables HDR output (needs gamescope or a compositor with HDR).', env: { PROTON_ENABLE_HDR: '1' } },
  { id: 'wined3d', group: 'Graphics', label: 'WineD3D (OpenGL)', description: 'Renders Direct3D through OpenGL instead of Vulkan; for GPUs without Vulkan.', env: { PROTON_USE_WINED3D: '1' }, conflicts: ['dxr'] },
  { id: 'dxr', group: 'Graphics', label: 'Ray tracing (DXR)', description: 'Enables DirectX ray tracing in VKD3D-Proton.', env: { VKD3D_CONFIG: 'dxr' }, conflicts: ['wined3d'] },
  { id: 'dxvk-frame-limit', group: 'Graphics', label: 'Frame limit 60 FPS', description: 'Caps the frame rate in DXVK (edit the value with a custom variable).', env: { DXVK_FRAME_RATE: '60' } },
];

const KEY_PATTERN = /^[A-Za-z_][A-Za-z0-9_]*$/;
const GROUP_ORDER: Toggle['group'][] = ['Performance', 'Overlay', 'Proton', 'Graphics'];

export const toggleGroups = (): { group: Toggle['group']; toggles: Toggle[] }[] =>
  GROUP_ORDER.map((group) => ({ group, toggles: TOGGLES.filter((t) => t.group === group) }));

export const newProfile = (name = 'New profile'): Profile => ({ id: crypto.randomUUID(), name, toggles: [], vars: [], args: '' });

const active = (profile: Profile): Toggle[] => TOGGLES.filter((t) => profile.toggles.includes(t.id));

/** Variables from the enabled toggles, overridden by the profile's own enabled variables. */
export const effectiveEnv = (profile: Profile): [string, string][] => {
  const env = new Map<string, string>();
  for (const t of active(profile)) for (const [k, v] of Object.entries(t.env ?? {})) env.set(k, v);
  for (const v of profile.vars) if (v.enabled && KEY_PATTERN.test(v.key)) env.set(v.key, v.value);
  return [...env];
};

export const validate = (profile: Profile): Issue[] => {
  const issues: Issue[] = [];
  const seen = new Set<string>();
  const toggleKeys = new Set(active(profile).flatMap((t) => Object.keys(t.env ?? {})));
  for (const v of profile.vars) {
    if (!v.key) {
      issues.push({ level: 'error', text: 'A variable has no name.' });
    } else if (!KEY_PATTERN.test(v.key)) {
      issues.push({ level: 'error', text: `“${v.key}” is not a valid variable name (letters, digits and underscore, not starting with a digit).` });
    } else if (seen.has(v.key)) {
      issues.push({ level: 'error', text: `“${v.key}” is defined more than once.` });
    } else if (toggleKeys.has(v.key) && v.enabled) {
      issues.push({ level: 'warning', text: `“${v.key}” overrides the value set by an enabled option.` });
    }
    seen.add(v.key);
    if (/[\r\n\0]/.test(v.value)) issues.push({ level: 'error', text: `The value of “${v.key}” contains a line break.` });
    if (v.key === 'LD_PRELOAD') issues.push({ level: 'warning', text: 'LD_PRELOAD affects every process started by the game, including Steam helpers.' });
  }
  const on = new Set(profile.toggles);
  for (const t of active(profile)) {
    for (const c of t.conflicts ?? []) {
      if (on.has(c) && t.id < c) issues.push({ level: 'warning', text: `“${t.label}” conflicts with “${TOGGLES.find((x) => x.id === c)!.label}”.` });
    }
  }
  if (/%command%/.test(profile.args)) issues.push({ level: 'error', text: 'Extra arguments must not contain %command%; it is added automatically.' });
  return issues;
};

export const shellQuote = (value: string): string => (/^[A-Za-z0-9_./:,=+@%-]*$/.test(value) && value !== '' ? value : `'${value.replace(/'/g, `'\\''`)}'`);

/** Steam "Launch options" string. */
export const steamLaunchOptions = (profile: Profile): string => {
  const env = effectiveEnv(profile).map(([k, v]) => `${k}=${shellQuote(v)}`);
  const wrappers = active(profile).flatMap((t) => (t.wrapper ? [t.wrapper] : []));
  return [...env, ...wrappers, '%command%', profile.args.trim()].filter(Boolean).join(' ');
};

/** One KEY=VALUE per line, as accepted by Lutris and Heroic environment editors. */
export const envLines = (profile: Profile): string => effectiveEnv(profile).map(([k, v]) => `${k}=${v}`).join('\n');

/** Wrapper commands (GameMode, MangoHud, ...) for launchers with a separate command-prefix field. */
export const wrapperCommand = (profile: Profile): string => active(profile).flatMap((t) => (t.wrapper ? [t.wrapper] : [])).join(' ');

const tokenize = (input: string): string[] => {
  const tokens: string[] = [];
  let cur = '';
  let quote: string | null = null;
  let has = false;
  for (let i = 0; i < input.length; i++) {
    const c = input[i];
    if (quote) {
      if (c === quote) quote = null;
      else if (c === '\\' && quote === '"' && i + 1 < input.length) cur += input[++i];
      else cur += c;
    } else if (c === '"' || c === "'") {
      quote = c;
      has = true;
    } else if (/\s/.test(c)) {
      if (cur || has) tokens.push(cur);
      cur = '';
      has = false;
    } else cur += c;
  }
  if (cur || has) tokens.push(cur);
  return tokens;
};

/** Turns a Steam-style launch string ("A=1 gamemoderun %command% -x") into a profile; known options become toggles. */
export const parseLaunchOptions = (input: string, name = 'Imported'): Profile => {
  const profile = newProfile(name);
  const tokens = tokenize(input);
  const cmd = tokens.indexOf('%command%');
  const before = cmd === -1 ? tokens : tokens.slice(0, cmd);
  const after = cmd === -1 ? [] : tokens.slice(cmd + 1);
  const rest: string[] = [];
  const vars: [string, string][] = [];
  for (const t of before) {
    const m = /^([A-Za-z_][A-Za-z0-9_]*)=(.*)$/s.exec(t);
    if (m && rest.length === 0) vars.push([m[1], m[2]]);
    else rest.push(t);
  }
  const used = new Set<number>();
  for (const toggle of TOGGLES) {
    if (toggle.wrapper && !toggle.env) {
      const w = toggle.wrapper.split(' ');
      const at = rest.findIndex((_, i) => w.every((p, j) => rest[i + j] === p));
      if (at !== -1) {
        w.forEach((_, j) => used.add(at + j));
        profile.toggles.push(toggle.id);
      }
    }
  }
  for (const toggle of TOGGLES) {
    if (!toggle.env) continue;
    const entries = Object.entries(toggle.env);
    if (entries.every(([k, v]) => vars.some(([vk, vv]) => vk === k && vv === v))) {
      for (const [k] of entries) vars.splice(vars.findIndex(([vk]) => vk === k), 1);
      profile.toggles.push(toggle.id);
    }
  }
  profile.vars = vars.map(([key, value]) => ({ key, value, enabled: true }));
  profile.args = [...rest.filter((_, i) => !used.has(i)), ...after].map((t) => (/\s/.test(t) ? shellQuote(t) : t)).join(' ');
  return profile;
};

export interface LauncherSetup {
  env: [string, string][];
  wrappers: string[];
  args: string;
}

/** The parts of a profile that launcher configs store separately. */
export const launcherSetup = (profile: Profile): LauncherSetup => ({
  env: effectiveEnv(profile),
  wrappers: active(profile).flatMap((t) => (t.wrapper ? [t.wrapper] : [])),
  args: profile.args.trim(),
});

export interface CurrentSetup {
  raw: string | null;
  env: [string, string][];
  wrappers: string[];
  args: string;
}

export const isEmptySetup = (c: CurrentSetup): boolean => !c.raw?.trim() && !c.env.length && !c.wrappers.length && !c.args.trim();

/** What a game is configured with right now, as a profile. */
export const profileFromCurrent = (current: CurrentSetup, name = 'Current'): Profile => {
  if (current.raw?.trim()) return parseLaunchOptions(current.raw, name);
  const env = current.env.map(([k, v]) => `${k}=${shellQuote(v)}`);
  return parseLaunchOptions([...env, ...current.wrappers, '%command%', current.args].filter(Boolean).join(' '), name);
};

/** Adds a profile on top of existing settings: its variables win, existing extras are kept. */
export const mergeProfile = (existing: Profile, added: Profile): Profile => {
  const vars = [...existing.vars.filter((v) => !added.vars.some((a) => a.key === v.key)), ...added.vars];
  const args = existing.args.includes(added.args.trim()) ? existing.args : `${existing.args} ${added.args}`.trim();
  const kept = existing.toggles.filter((id) => !TOGGLES.find((t) => t.id === id)?.conflicts?.some((c) => added.toggles.includes(c)));
  return { ...added, toggles: [...new Set([...kept, ...added.toggles])], vars, args };
};
