import { mySystems, system, type SavedSystem, type SystemInfo } from '../api';
import { settings } from '../settings';
import { syncSystem } from '../systemSync';
import { esc, pageHeader, toast } from '../ui';
import type { View } from './types';

/** Hardware report in fastfetch-style "Key: value" lines, which the website's hardware detector understands. */
const asText = (i: SystemInfo): string => {
  const opengl = /^(Mesa|NVIDIA)\b/i.test(i.driverVersion) ? `\nOpenGL: 4.6 ${i.driverVersion}` : '';
  return [
    `OS: ${i.distro} ${i.architecture}`,
    `Kernel: ${i.kernel}`,
    i.desktop && `DE: ${i.desktop}`,
    i.displayServer && `WM: ${i.displayServer === 'wayland' ? 'Wayland' : 'X11'}`,
    `CPU: ${i.cpu}`,
    `GPU: ${i.gpuVendor} ${i.gpuModel}`.trim(),
  ].filter(Boolean).join('\n') + opengl + (i.ramGb ? `\nMemory: ${i.ramGb} GB` : '');
};

const KINDS: Record<string, string> = { desktop: 'Desktop PC', laptop: 'Laptop', handheld: 'Handheld', server: 'Server', other: 'Other' };

type Field = { key: keyof SystemInfo; label: string; options?: Record<string, string>; list?: string[]; type?: string };

const DISTROS = ['Arch Linux', 'Bazzite', 'CachyOS', 'Debian 12', 'Debian 13', 'EndeavourOS', 'Fedora Linux 42', 'Fedora Linux 43', 'Fedora Linux 44', 'Garuda Linux', 'Linux Mint 22', 'Manjaro', 'NixOS', 'openSUSE Leap', 'openSUSE Tumbleweed', 'Pop!_OS 24.04', 'SteamOS', 'Ubuntu 22.04', 'Ubuntu 24.04', 'Ubuntu 25.10', 'Zorin OS'];
const DESKTOPS = ['Budgie', 'Cinnamon', 'COSMIC', 'Deepin', 'GNOME', 'Hyprland', 'i3', 'KDE Plasma', 'LXQt', 'MATE', 'Sway', 'XFCE'];

// Same fields, order, labels and choices as the system form on the website.
const FIELDS: Field[] = [
  { key: 'distro', label: 'Distribution', list: DISTROS },
  { key: 'kernel', label: 'Kernel' },
  { key: 'cpuVendor', label: 'CPU vendor', options: { AMD: 'AMD', Intel: 'Intel', Apple: 'Apple', Qualcomm: 'Qualcomm' } },
  { key: 'cpu', label: 'CPU' },
  { key: 'gpuModel', label: 'GPU model' },
  { key: 'gpuVendor', label: 'GPU', options: { AMD: 'AMD', NVIDIA: 'NVIDIA', Intel: 'Intel' } },
  { key: 'driverVersion', label: 'Driver' },
  { key: 'ramGb', label: 'RAM (GB)', type: 'number' },
  { key: 'architecture', label: 'Architecture', options: { x86_64: '64-bit (x86_64)', i686: '32-bit (x86)', aarch64: 'ARM 64-bit (aarch64)' } },
  { key: 'desktop', label: 'Desktop environment', list: DESKTOPS },
  { key: 'displayServer', label: 'Display server', options: { wayland: 'Wayland', x11: 'X11' } },
];

const specsForm = (specs: Partial<SystemInfo>, id: string): string => FIELDS.map((f) => {
  const value = String(specs[f.key] ?? '');
  const name = `name="${f.key}"`;
  const input = f.options
    ? `<select ${name} class="field"><option value="">—</option>${Object.entries(f.options).map(([k, v]) => `<option value="${k}"${k === value ? ' selected' : ''}>${v}</option>`).join('')}</select>`
    : `<input ${name} class="field" value="${esc(value)}"${f.type === 'number' ? ' type="number" min="1" max="4096"' : ''}${f.list ? ` list="dl-${f.key}-${esc(id)}"` : ''}>${f.list ? `<datalist id="dl-${f.key}-${esc(id)}">${f.list.map((o) => `<option value="${esc(o)}">`).join('')}</datalist>` : ''}`;
  return `<label class="space-y-1"><span class="text-xs text-gray-500">${f.label}</span>${input}</label>`;
}).join('');

const readSpecs = (data: FormData, keep: Partial<SystemInfo>): Partial<SystemInfo> => {
  const out: Record<string, unknown> = { cpuFeatures: (keep as Record<string, unknown>).cpuFeatures ?? null };
  for (const { key } of FIELDS) out[key] = String(data.get(key) ?? '').trim();
  return out as Partial<SystemInfo>;
};

/** Lists the systems saved on the website profile and lets the user edit, refresh, default or delete them. */
const mountSaved = (host: HTMLElement, systems: SavedSystem[], detected: SystemInfo, reload: () => void): void => {
  if (!systems.length) return;
  const synced = settings.get().syncSystemId;
  const kindOptions = (cur: string) => Object.entries(KINDS).map(([k, v]) => `<option value="${k}"${k === cur ? ' selected' : ''}>${v}</option>`).join('');
  host.innerHTML = `<h2 class="eyebrow">Your saved systems</h2>${systems.map((x) => `
    <article class="card p-5" data-id="${esc(x.id)}">
      <div class="flex flex-wrap items-center gap-3">
        <h3 class="font-semibold text-white">${esc(x.name)}</h3>
        <span class="rounded-full bg-white/5 px-2 py-0.5 text-xs text-gray-400">${esc(KINDS[x.kind] ?? x.kind)}</span>
        ${x.default ? '<span class="rounded-full bg-violet-500/20 px-2 py-0.5 text-xs text-violet-300">Default</span>' : ''}
        ${synced === x.id ? '<span class="rounded-full bg-emerald-500/20 px-2 py-0.5 text-xs text-emerald-300">Synced with this PC</span>' : ''}
        <div class="ml-auto flex flex-wrap gap-2">
          <button class="btn btn-ghost" data-act="edit">Edit</button>
          <button class="btn btn-ghost" data-act="refresh" title="Overwrite with the hardware detected on this computer">Update from this PC</button>
          <button class="btn btn-ghost" data-act="sync" title="Update this system automatically with the hardware detected whenever the app starts">${synced === x.id ? 'Stop syncing' : 'Keep in sync'}</button>
          ${x.default ? '' : '<button class="btn btn-ghost" data-act="default">Make default</button>'}
          <button class="btn btn-danger" data-act="delete">Delete</button>
        </div>
      </div>
      <p class="mt-2 text-sm text-gray-400">${esc([x.specs.cpu, x.specs.gpuModel, x.specs.ramGb ? `${x.specs.ramGb} GB` : '', x.specs.distro].filter(Boolean).join(' · ') || 'No hardware details')}</p>
      <form class="mt-4 hidden space-y-3" data-form>
        <div class="grid gap-3 sm:grid-cols-2">
          <label class="space-y-1"><span class="text-xs text-gray-500">Name</span><input name="name" required maxlength="60" class="field" value="${esc(x.name)}"></label>
          <label class="space-y-1"><span class="text-xs text-gray-500">Type</span><select name="kind" class="field">${kindOptions(x.kind)}</select></label>
          ${specsForm(x.specs, x.id)}
        </div>
        <div class="flex gap-3"><button class="btn btn-primary">Save changes</button><button type="button" class="btn btn-ghost" data-act="cancel">Cancel</button></div>
      </form>
    </article>`).join('')}`;

  const run = async (job: () => Promise<unknown>, ok: string) => {
    try {
      await job();
      toast(ok);
      reload();
    } catch (err) {
      toast(String(err), 'err');
    }
  };

  host.addEventListener('click', (e) => {
    const btn = (e.target as HTMLElement).closest<HTMLElement>('[data-act]');
    const card = btn?.closest<HTMLElement>('[data-id]');
    const sys = systems.find((x) => x.id === card?.dataset.id);
    if (!btn || !card || !sys) return;
    const form = card.querySelector<HTMLFormElement>('[data-form]')!;
    switch (btn.dataset.act) {
      case 'edit': form.classList.toggle('hidden'); break;
      case 'cancel': form.classList.add('hidden'); break;
      case 'sync':
        settings.save({ ...settings.get(), syncSystemId: settings.get().syncSystemId === sys.id ? '' : sys.id });
        if (settings.get().syncSystemId) void syncSystem();
        reload();
        break;
      case 'default': void run(() => mySystems.makeDefault(sys.id), 'Default system changed.'); break;
      case 'delete':
        if (confirm(`Delete “${sys.name}”?`)) void run(() => mySystems.remove(sys.id), 'System deleted.');
        break;
      case 'refresh':
        if (confirm(`Replace the hardware of “${sys.name}” with this computer?`)) void run(() => mySystems.update(sys.id, sys.name, sys.kind, { ...detected, cpuFeatures: (sys.specs as Record<string, unknown>).cpuFeatures } as Partial<SystemInfo>), 'System updated.');
        break;
    }
  });
  host.addEventListener('submit', (e) => {
    e.preventDefault();
    const form = e.target as HTMLFormElement;
    const sys = systems.find((x) => x.id === form.closest<HTMLElement>('[data-id]')?.dataset.id);
    if (!sys) return;
    const data = new FormData(form);
    void run(() => mySystems.update(sys.id, String(data.get('name')), String(data.get('kind')), readSpecs(data, sys.specs)), 'System updated.');
  });
};

export const systemView: View = async (root) => {
  const info = await system.info();
  const saved = settings.get().token ? (await mySystems.list().catch(() => ({ systems: [] }))).systems : [];
  const same = saved.find((x) => (x.specs.cpu ?? '') === info.cpu && (x.specs.gpuModel ?? '') === info.gpuModel);
  const text = asText(info);
  const signedIn = Boolean(settings.get().token);
  const url = `${settings.get().apiUrl.replace(/\/$/, '')}/profile/system`;
  const row = (label: string, value: string | number) => `<div class="flex justify-between gap-4 border-b border-white/5 py-2 text-sm last:border-0"><dt class="text-gray-500">${label}</dt><dd class="text-right text-gray-200">${esc(value || '—')}</dd></div>`;

  root.innerHTML = `${pageHeader('My system', 'What the app detected on this computer.')}
    <div class="grid max-w-4xl gap-5 lg:grid-cols-2">
      <section class="card p-5"><h2 class="eyebrow mb-2">Detected hardware</h2><dl>
        ${row('Distribution', info.distro)}${row('Kernel', info.kernel)}${row('Desktop', `${info.desktop} ${info.displayServer}`.trim())}
        ${row('CPU', info.cpu)}${row('GPU', info.gpuModel)}${row('Driver', info.driverVersion)}${row('RAM', info.ramGb ? `${info.ramGb} GB` : '')}${row('Architecture', info.architecture)}
      </dl></section>
      ${signedIn ? `<form id="save" class="card space-y-3 p-5">
        <h2 class="eyebrow">Create from this device</h2>
        <p class="text-sm text-gray-400">${same ? `This computer is already saved as <b class="text-white">${esc(same.name)}</b>${same.default ? ' (default)' : ''}; you can still add another entry.` : 'Reports can then be prefilled with this system.'}</p>
        <input name="name" required maxlength="60" class="field" value="${esc(settings.get().username ? `${settings.get().username}'s PC` : 'My PC')}">
        <select name="kind" class="field">${Object.entries(KINDS).map(([k, v]) => `<option value="${k}">${v}</option>`).join('')}</select>
        <div class="flex flex-wrap items-center gap-3"><button class="btn btn-primary">Create system</button><button type="button" id="open-profile" class="btn btn-ghost">Manage on the website</button></div>
      </form>` : `<section class="card space-y-3 p-5"><h2 class="eyebrow">Use it on the website</h2>
        <p class="text-sm text-gray-400">Sign in under Settings to save this system directly, or copy the text below and paste it into the system assistant on the website.</p></section>`}
      ${signedIn ? '<section id="saved" class="space-y-3 lg:col-span-2"></section>' : ''}
      <section class="card space-y-3 p-5 lg:col-span-2">
        <h2 class="eyebrow">Copy for the hardware detector</h2>
        <p class="text-sm text-gray-400">Paste this into the system assistant on the website (it understands fastfetch, inxi and Steam output).</p>
        <pre class="max-h-56 overflow-auto rounded-xl bg-black/40 p-3 font-mono text-xs text-gray-200 select-text">${esc(text)}</pre>
        <div class="flex gap-3"><button id="copy" class="btn btn-primary">Copy</button><button id="open" class="btn btn-ghost">Open my system on the website</button></div>
      </section>
    </div>`;

  if (signedIn) mountSaved(root.querySelector<HTMLElement>('#saved')!, saved, info, () => void systemView(root, []));
  root.querySelector('#copy')!.addEventListener('click', () => {
    void navigator.clipboard.writeText(text).then(() => toast('Copied to the clipboard.'), () => toast('Copy failed.', 'err'));
  });
  root.querySelector('#open-profile')?.addEventListener('click', () => void system.openUrl(url));
  root.querySelector('#open')!.addEventListener('click', () => void system.openUrl(url));

  root.querySelector<HTMLFormElement>('#save')?.addEventListener('submit', async (e) => {
    e.preventDefault();
    const form = e.currentTarget as HTMLFormElement;
    const data = new FormData(form);
    const btn = form.querySelector('button')!;
    btn.disabled = true;
    try {
      const r = await mySystems.save(String(data.get('name')), String(data.get('kind')), info);
      toast(`Saved as “${r.name}”. You can see it on the website under My system.`);
      void systemView(root, []);
    } catch (err) {
      toast(String(err), 'err');
    } finally {
      btn.disabled = false;
    }
  });
};
