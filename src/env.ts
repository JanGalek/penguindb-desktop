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
  group: 'Performance' | 'Overlay' | 'Proton' | 'Graphics' | 'Compatibility' | 'Debug';
  label: string;
  description: string;
  env?: Record<string, string>;
  wrapper?: string;
  conflicts?: string[];
  /** Enabled together with at least one of these options it makes sense (any-of). */
  requires?: string[];
  /** Only useful with these GPU vendors. */
  gpu?: GpuVendor[];
  /** Needs a Wayland or an X11 session. */
  session?: 'wayland' | 'x11';
  /** Minimum kernel, e.g. [6, 14]. */
  kernel?: [number, number];
  /** Wrappers with a lower number are placed first (outermost). */
  wrapperOrder?: number;
}

export type GpuVendor = 'NVIDIA' | 'AMD' | 'Intel';

export interface Hardware {
  gpuVendor: string;
  kernel: string;
  displayServer: string;
}

export interface Issue {
  level: 'error' | 'warning';
  text: string;
}

export const TOGGLES: Toggle[] = [
  { id: 'gamemode', group: 'Performance', label: 'GameMode', description: 'Runs the game through gamemoderun (CPU governor and scheduler tweaks).', wrapper: 'gamemoderun' },
  { id: 'glthread', group: 'Performance', label: 'Mesa threaded GL', description: 'Offloads OpenGL calls to a separate thread (Mesa drivers).', env: { mesa_glthread: 'true' }, gpu: ['AMD', 'Intel'] },
  { id: 'nv-threaded', group: 'Performance', label: 'NVIDIA threaded optimizations', description: 'Enables the proprietary driver’s threaded OpenGL path.', env: { __GL_THREADED_OPTIMIZATIONS: '1' }, gpu: ['NVIDIA'] },
  { id: 'shader-cache', group: 'Performance', label: 'Large shader cache', description: 'Raises the NVIDIA shader disk cache limit to avoid stutter after cache eviction.', env: { __GL_SHADER_DISK_CACHE_SIZE: '10737418240', __GL_SHADER_DISK_CACHE_SKIP_CLEANUP: '1' }, gpu: ['NVIDIA'] },
  { id: 'mangohud', group: 'Overlay', label: 'MangoHud', description: 'Shows an FPS and frame time overlay.', wrapper: 'mangohud' },
  { id: 'dxvk-hud', group: 'Overlay', label: 'DXVK HUD', description: 'Shows DXVK’s built-in FPS and GPU load overlay.', env: { DXVK_HUD: 'fps,gpuload' } },
  { id: 'gamescope', group: 'Overlay', label: 'Gamescope', description: 'Runs the game inside a gamescope session (fullscreen).', wrapper: 'gamescope -f --', wrapperOrder: -1 },
  { id: 'wayland', group: 'Proton', label: 'Native Wayland', description: 'Uses Proton’s experimental Wayland driver instead of XWayland.', env: { PROTON_ENABLE_WAYLAND: '1' }, session: 'wayland', conflicts: ['sdl-x11'] },
  { id: 'ntsync', group: 'Proton', label: 'NTSync', description: 'Uses the kernel NTSync driver for synchronisation (needs kernel 6.14+).', env: { PROTON_USE_NTSYNC: '1' }, conflicts: ['no-sync'], kernel: [6, 14] },
  { id: 'no-sync', group: 'Proton', label: 'Disable esync/fsync', description: 'Fallback for games that hang or crash with the default synchronisation.', env: { PROTON_NO_ESYNC: '1', PROTON_NO_FSYNC: '1' }, conflicts: ['ntsync'] },
  { id: 'nvapi', group: 'Proton', label: 'NVAPI (DLSS)', description: 'Exposes NVAPI so DLSS and NVIDIA-only options work.', env: { PROTON_ENABLE_NVAPI: '1' }, gpu: ['NVIDIA'], conflicts: ['dxvk-nvapi'] },
  { id: 'hdr', group: 'Proton', label: 'HDR', description: 'Enables HDR output (needs gamescope or a compositor with HDR).', env: { PROTON_ENABLE_HDR: '1' }, requires: ['wayland', 'gamescope'] },
  { id: 'wined3d', group: 'Graphics', label: 'WineD3D (OpenGL)', description: 'Renders Direct3D through OpenGL instead of Vulkan; for GPUs without Vulkan.', env: { PROTON_USE_WINED3D: '1' }, conflicts: ['dxr', 'd3d8', 'dxvk-async', 'dxvk-nvapi', 'vkd3d-fl', 'nvapi', 'dxvk-hdr', 'dxvk-frame-limit'] },
  { id: 'dxr', group: 'Graphics', label: 'Ray tracing (DXR)', description: 'Enables DirectX ray tracing in VKD3D-Proton.', env: { VKD3D_CONFIG: 'dxr' }, conflicts: ['wined3d'], gpu: ['NVIDIA', 'AMD'] },
  { id: 'dxvk-frame-limit', group: 'Graphics', label: 'Frame limit 60 FPS', description: 'Caps the frame rate in DXVK (edit the value with a custom variable).', env: { DXVK_FRAME_RATE: '60' } },
  { id: 'radv-gpl', group: 'Performance', label: 'RADV graphics pipeline library', description: 'Compiles shaders ahead of time on AMD (RADV) to reduce shader stutter.', env: { RADV_PERFTEST: 'gpl' }, gpu: ['AMD'] },
  { id: 'vsync-off-nv', group: 'Performance', label: 'Disable VSync (NVIDIA OpenGL)', description: 'Turns off vertical sync for OpenGL games on the proprietary NVIDIA driver.', env: { __GL_SYNC_TO_VBLANK: '0' }, gpu: ['NVIDIA'] },
  { id: 'mesa-immediate', group: 'Performance', label: 'Mesa immediate present mode', description: 'Presents frames immediately (no vsync) on Mesa Vulkan drivers; may tear.', env: { MESA_VK_WSI_PRESENT_MODE: 'immediate' }, gpu: ['AMD', 'Intel'] },
  { id: 'pulse-latency', group: 'Performance', label: 'PulseAudio latency 60 ms', description: 'Fixes crackling audio in many Wine games.', env: { PULSE_LATENCY_MSEC: '60' } },
  { id: 'dxvk-async', group: 'Graphics', label: 'DXVK async shaders', description: 'Compiles shaders asynchronously to cut stutter (needs a DXVK build or Proton fork that supports it, for example GE-Proton).', env: { DXVK_ASYNC: '1' } },
  { id: 'dxvk-nvapi', group: 'Graphics', label: 'DXVK-NVAPI', description: 'Enables DXVK-NVAPI for DLSS in plain Wine (Proton: use NVAPI above).', env: { DXVK_ENABLE_NVAPI: '1' }, gpu: ['NVIDIA'], conflicts: ['nvapi', 'wined3d'] },
  { id: 'vkd3d-fl', group: 'Graphics', label: 'VKD3D feature level 12.2', description: 'Reports Direct3D 12 feature level 12.2 to games.', env: { VKD3D_FEATURE_LEVEL: '12_2' } },
  { id: 'd3d8', group: 'Graphics', label: 'DXVK for Direct3D 8', description: 'Translates old Direct3D 8 games through DXVK (Proton 9+).', env: { PROTON_DXVK_D3D8: '1' } },
  { id: 'no-d3d11', group: 'Graphics', label: 'Disable Direct3D 11', description: 'Forces a game to fall back to Direct3D 9 or 10 when D3D11 misbehaves.', env: { PROTON_NO_D3D11: '1' } },
  { id: 'fsr', group: 'Graphics', label: 'Fullscreen FSR', description: 'Upscales lower resolutions with FSR in fullscreen (Wine-GE / Proton-GE).', env: { WINE_FULLSCREEN_FSR: '1' } },
  { id: 'laa', group: 'Compatibility', label: 'Large address aware', description: 'Lets 32-bit games use more than 2 GB of memory.', env: { PROTON_FORCE_LARGE_ADDRESS_AWARE: '1' } },
  { id: 'no-xalia', group: 'Compatibility', label: 'Disable Xalia', description: 'Turns off the gamepad-to-UI helper that can interfere with some games.', env: { PROTON_USE_XALIA: '0' } },
  { id: 'wow64', group: 'Compatibility', label: 'Experimental WoW64', description: 'Runs 32-bit games without 32-bit system libraries (new Proton builds).', env: { PROTON_USE_WOW64: '1' } },
  { id: 'no-decoration', group: 'Compatibility', label: 'No window decorations', description: 'Removes the window frame, useful for borderless fullscreen problems.', env: { PROTON_NO_WM_DECORATION: '1' } },
  { id: 'sdl-x11', group: 'Compatibility', label: 'SDL uses X11', description: 'Forces SDL-based games to run through XWayland instead of native Wayland.', env: { SDL_VIDEODRIVER: 'x11' }, conflicts: ['wayland', 'sdl-wayland'] },
  { id: 'xwayland-wait', group: 'Compatibility', label: 'Do not wait for XWayland', description: 'Avoids freezes at launch on some Wayland setups.', env: { vk_xwayland_wait_ready: 'false' }, session: 'wayland' },
  { id: 'ge-hdr', group: 'Compatibility', label: 'HDR in Vulkan WSI', description: 'Enables the Vulkan HDR layer that Proton HDR relies on.', env: { ENABLE_HDR_WSI: '1' }, requires: ['hdr'] },
  { id: 'proton-log', group: 'Debug', label: 'Proton log', description: 'Writes steam-<appid>.log to your home folder for bug reports.', env: { PROTON_LOG: '1' } },
  { id: 'dxvk-log', group: 'Debug', label: 'DXVK log level', description: 'Prints DXVK warnings and errors to the log.', env: { DXVK_LOG_LEVEL: 'warn' } },
  { id: 'wine-debug', group: 'Debug', label: 'Quiet Wine debug output', description: 'Silences Wine’s debug channels, which can slightly help performance.', env: { WINEDEBUG: '-all' } },
  { id: 'mesa-debug', group: 'Debug', label: 'Mesa debug log', description: 'Prints Mesa driver messages (verbose).', env: { MESA_DEBUG: '1' } },
  { id: 'vblank-off', group: 'Performance', label: 'Disable VSync (Mesa)', description: 'Turns off vertical sync for OpenGL games on Mesa drivers; may tear.', env: { vblank_mode: '0' }, gpu: ['AMD', 'Intel'] },
  { id: 'mesa-shader-cache', group: 'Performance', label: 'Large Mesa shader cache', description: 'Raises the Mesa shader disk cache to 10 GB to avoid stutter after eviction.', env: { MESA_SHADER_CACHE_MAX_SIZE: '10G' }, gpu: ['AMD', 'Intel'] },
  { id: 'amd-radv', group: 'Performance', label: 'Prefer RADV', description: 'Picks the open-source RADV Vulkan driver when AMDVLK or AMDGPU-PRO are also installed.', env: { AMD_VULKAN_ICD: 'RADV' }, gpu: ['AMD'] },
  { id: 'anti-lag', group: 'Performance', label: 'Mesa Anti-Lag', description: 'Reduces input latency through the Mesa Vulkan layer (Mesa 25.1+, RDNA GPUs).', env: { ENABLE_LAYER_MESA_ANTI_LAG: '1' }, gpu: ['AMD'] },
  { id: 'nv-lowlatency', group: 'Performance', label: 'NVIDIA low latency', description: 'Limits queued frames to one for lower input lag in OpenGL games (proprietary driver).', env: { __GL_MaxFramesAllowed: '1' }, gpu: ['NVIDIA'] },
  { id: 'prime-nvidia', group: 'Performance', label: 'Run on NVIDIA GPU (hybrid laptop)', description: 'PRIME render offload to the NVIDIA GPU on laptops with integrated graphics.', env: { __NV_PRIME_RENDER_OFFLOAD: '1', __VK_LAYER_NV_optimus: 'NVIDIA_only', __GLX_VENDOR_LIBRARY_NAME: 'nvidia' }, conflicts: ['dri-prime'] },
  { id: 'dri-prime', group: 'Performance', label: 'Run on discrete GPU (Mesa)', description: 'DRI_PRIME offload to the second GPU on hybrid laptops with Mesa drivers.', env: { DRI_PRIME: '1' }, conflicts: ['prime-nvidia'] },
  { id: 'vkbasalt', group: 'Overlay', label: 'vkBasalt', description: 'Applies post-processing (sharpening, SMAA) through the vkBasalt layer; it must be installed.', env: { ENABLE_VKBASALT: '1' } },
  { id: 'obs-capture', group: 'Overlay', label: 'OBS Game Capture', description: 'Lets OBS capture the game through obs-vkcapture (must be installed).', wrapper: 'obs-gamecapture' },
  { id: 'dlss-upgrade', group: 'Proton', label: 'Newest DLSS', description: 'Swaps in the latest DLSS libraries (recent Proton builds only).', env: { PROTON_DLSS_UPGRADE: '1' }, gpu: ['NVIDIA'], requires: ['nvapi'] },
  { id: 'dlss-indicator', group: 'Proton', label: 'DLSS indicator', description: 'Shows an on-screen DLSS status label to confirm it is active.', env: { PROTON_DLSS_INDICATOR: '1' }, gpu: ['NVIDIA'], requires: ['nvapi'] },
  { id: 'nv-expose', group: 'Proton', label: 'Do not hide NVIDIA GPU', description: 'Stops Proton from hiding the NVIDIA GPU from games that need to detect it for DLSS.', env: { PROTON_HIDE_NVIDIA_GPU: '0' }, gpu: ['NVIDIA'], requires: ['nvapi'] },
  { id: 'dxvk-hdr', group: 'Graphics', label: 'DXVK HDR', description: 'Lets DXVK output HDR; needs HDR enabled in the session or gamescope.', env: { DXVK_HDR: '1' }, requires: ['hdr'] },
  { id: 'old-gl', group: 'Graphics', label: 'Old OpenGL version string', description: 'Reports a legacy OpenGL string for old games that refuse modern drivers.', env: { PROTON_OLD_GL_STRING: '1' } },
  { id: 'game-drive', group: 'Compatibility', label: 'Map game drive', description: 'Exposes the game library as a separate drive for games that check install paths.', env: { PROTON_SET_GAME_DRIVE: '1' } },
  { id: 'sdl-wayland', group: 'Compatibility', label: 'SDL uses Wayland', description: 'Runs native SDL games on Wayland instead of XWayland.', env: { SDL_VIDEODRIVER: 'wayland' }, session: 'wayland', conflicts: ['sdl-x11'] },
];

const KEY_PATTERN = /^[A-Za-z_][A-Za-z0-9_]*$/;
const GROUP_ORDER: Toggle['group'][] = ['Performance', 'Overlay', 'Proton', 'Graphics', 'Compatibility', 'Debug'];

export const toggleGroups = (): { group: Toggle['group']; toggles: Toggle[] }[] =>
  GROUP_ORDER.map((group) => ({ group, toggles: TOGGLES.filter((t) => t.group === group) }));

export const newProfile = (name = 'New profile'): Profile => ({ id: crypto.randomUUID(), name, toggles: [], vars: [], args: '' });

const active = (profile: Profile): Toggle[] => TOGGLES.filter((t) => profile.toggles.includes(t.id));

const wrappersOf = (profile: Profile): string[] =>
  active(profile).filter((t) => t.wrapper).sort((a, b) => (a.wrapperOrder ?? 0) - (b.wrapperOrder ?? 0)).map((t) => t.wrapper!);

/** Variables from the enabled toggles, overridden by the profile's own enabled variables. */
export const effectiveEnv = (profile: Profile): [string, string][] => {
  const env = new Map<string, string>();
  for (const t of active(profile)) for (const [k, v] of Object.entries(t.env ?? {})) env.set(k, v);
  for (const v of profile.vars) if (v.enabled && KEY_PATTERN.test(v.key)) env.set(v.key, v.value);
  return [...env];
};

const byId = (id: string): Toggle => TOGGLES.find((t) => t.id === id) ?? { id, group: 'Debug', label: id, description: '' };

const conflicting = (a: Toggle, b: Toggle): boolean => !!a.conflicts?.includes(b.id) || !!b.conflicts?.includes(a.id);

const kernelAtLeast = (release: string, [major, minor]: [number, number]): boolean => {
  const m = /^(\d+)\.(\d+)/.exec(release);
  return !m || +m[1] > major || (+m[1] === major && +m[2] >= minor);
};

/** What the detected hardware and session say about a toggle; unknown values never warn. */
export const hardwareIssues = (t: Toggle, hw: Hardware): string[] => {
  const out: string[] = [];
  if (t.gpu && hw.gpuVendor && !t.gpu.some((g) => g === hw.gpuVendor)) out.push(`“${t.label}” is meant for ${t.gpu.join('/')} GPUs; yours is ${hw.gpuVendor}.`);
  const session = hw.displayServer.toLowerCase();
  if (t.session && session && !session.includes(t.session)) out.push(`“${t.label}” needs a ${t.session === 'wayland' ? 'Wayland' : 'X11'} session; you are on ${hw.displayServer}.`);
  if (t.kernel && !kernelAtLeast(hw.kernel, t.kernel)) out.push(`“${t.label}” needs kernel ${t.kernel.join('.')}+; you have ${hw.kernel}.`);
  return out;
};

export const validate = (profile: Profile, hw?: Hardware): Issue[] => {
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
  const label = (id: string) => TOGGLES.find((x) => x.id === id)?.label ?? id;
  const warned = new Set<string>();
  for (const t of active(profile)) {
    for (const c of TOGGLES.filter((o) => on.has(o.id) && o.id !== t.id && conflicting(t, o))) {
      const key = [t.id, c.id].sort().join('|');
      if (!warned.has(key)) issues.push({ level: 'warning', text: `“${t.label}” conflicts with “${c.label}”.` });
      warned.add(key);
    }
    if (t.requires?.length && !t.requires.some((r) => on.has(r))) {
      issues.push({ level: 'warning', text: `“${t.label}” needs ${t.requires.map((r) => `“${label(r)}”`).join(' or ')}.` });
    }
    if (hw) for (const text of hardwareIssues(t, hw)) issues.push({ level: 'warning', text });
  }
  if (/%command%/.test(profile.args)) issues.push({ level: 'error', text: 'Extra arguments must not contain %command%; it is added automatically.' });
  return issues;
};

export const shellQuote = (value: string): string => (/^[A-Za-z0-9_./:,=+@%-]*$/.test(value) && value !== '' ? value : `'${value.replace(/'/g, `'\\''`)}'`);

/** Steam "Launch options" string. */
export const steamLaunchOptions = (profile: Profile): string => {
  const env = effectiveEnv(profile).map(([k, v]) => `${k}=${shellQuote(v)}`);
  const wrappers = wrappersOf(profile);
  return [...env, ...wrappers, '%command%', profile.args.trim()].filter(Boolean).join(' ');
};

/** One KEY=VALUE per line, as accepted by Lutris and Heroic environment editors. */
export const envLines = (profile: Profile): string => effectiveEnv(profile).map(([k, v]) => `${k}=${v}`).join('\n');

/** Wrapper commands (GameMode, MangoHud, ...) for launchers with a separate command-prefix field. */
export const wrapperCommand = (profile: Profile): string => wrappersOf(profile).join(' ');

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
  wrappers: wrappersOf(profile),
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
  const kept = existing.toggles.filter((id) => !!added.toggles.some((a) => conflicting(byId(id), byId(a))));
  return { ...added, toggles: [...new Set([...kept, ...added.toggles])], vars, args };
};
