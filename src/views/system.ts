import { mySystems, system, type SystemInfo } from '../api';
import { settings } from '../settings';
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
    `GPU: ${i.gpuModel}`,
  ].filter(Boolean).join('\n') + opengl + (i.ramGb ? `\nMemory: 0 MiB / ${i.ramGb.toFixed(2)} GiB` : '');
};

const KINDS: Record<string, string> = { desktop: 'Desktop PC', laptop: 'Laptop', handheld: 'Handheld', server: 'Server', other: 'Other' };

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
      ${signedIn && same ? `<section class="card space-y-3 p-5"><h2 class="eyebrow">Saved on your profile</h2>
        <p class="text-sm text-gray-300">This computer is already saved as <b class="text-white">${esc(same.name)}</b>${same.default ? ' (default)' : ''}.</p>
        <button id="open-profile" class="btn btn-ghost">Manage my systems on the website</button></section>` : signedIn ? `<form id="save" class="card space-y-3 p-5">
        <h2 class="eyebrow">Save to your profile</h2>
        <p class="text-sm text-gray-400">Reports can then be prefilled with this system.</p>
        <input name="name" required maxlength="60" class="field" value="${esc(settings.get().username ? `${settings.get().username}'s PC` : 'My PC')}">
        <select name="kind" class="field">${Object.entries(KINDS).map(([k, v]) => `<option value="${k}">${v}</option>`).join('')}</select>
        <div class="flex items-center gap-3"><button class="btn btn-primary">Save system</button>${saved.length ? `<span class="text-sm text-gray-500">${saved.length} already saved</span>` : ''}</div>
      </form>` : `<section class="card space-y-3 p-5"><h2 class="eyebrow">Use it on the website</h2>
        <p class="text-sm text-gray-400">Sign in under Settings to save this system directly, or copy the text below and paste it into the system assistant on the website.</p></section>`}
      <section class="card space-y-3 p-5 lg:col-span-2">
        <h2 class="eyebrow">Copy for the hardware detector</h2>
        <p class="text-sm text-gray-400">Paste this into the system assistant on the website (it understands fastfetch, inxi and Steam output).</p>
        <pre class="max-h-56 overflow-auto rounded-xl bg-black/40 p-3 font-mono text-xs text-gray-200 select-text">${esc(text)}</pre>
        <div class="flex gap-3"><button id="copy" class="btn btn-primary">Copy</button><button id="open" class="btn btn-ghost">Open my system on the website</button></div>
      </section>
    </div>`;

  root.querySelector('#copy')!.addEventListener('click', () => {
    void navigator.clipboard.writeText(text).then(() => toast('Copied to the clipboard.'), () => toast('Copy failed.', 'err'));
  });
  root.querySelector('#open')!.addEventListener('click', () => void system.openUrl(url));
  root.querySelector('#open-profile')?.addEventListener('click', () => void system.openUrl(url));

  root.querySelector<HTMLFormElement>('#save')?.addEventListener('submit', async (e) => {
    e.preventDefault();
    const form = e.currentTarget as HTMLFormElement;
    const data = new FormData(form);
    const btn = form.querySelector('button')!;
    btn.disabled = true;
    try {
      const r = await mySystems.save(String(data.get('name')), String(data.get('kind')), info);
      toast(`Saved as “${r.name}”. You can see it on the website under My system.`);
    } catch (err) {
      toast(String(err), 'err');
    } finally {
      btn.disabled = false;
    }
  });
};
