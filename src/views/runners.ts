import { listen } from '@tauri-apps/api/event';
import { Release, RunnerDir, RunnerProgress, runners } from '../api';
import { errorBox, esc, pageHeader, spinner, toast } from '../ui';
import type { View } from './types';

const formatSize = (bytes: number): string =>
  bytes >= 1 << 30 ? `${(bytes / (1 << 30)).toFixed(1)} GB` : `${Math.max(1, Math.round(bytes / (1 << 20)))} MB`;

const SOURCES = [
  { id: 'ge-proton', label: 'GE-Proton', kind: 'proton', hint: 'Proton with extra patches and codecs, from GloriousEggroll.' },
  { id: 'proton-cachyos', label: 'Proton-CachyOS', kind: 'proton', hint: 'Performance-tuned Proton build from CachyOS.' },
  { id: 'umu-proton', label: 'UMU-Proton', kind: 'proton', hint: 'Proton build of the Open Wine Components project, used by umu-launcher.' },
  { id: 'proton-sarek', label: 'Proton-Sarek', kind: 'proton', hint: 'Proton for older GPUs without full Vulkan support.' },
  { id: 'wine-ge', label: 'Wine-GE', kind: 'wine', hint: 'Wine with game patches from GloriousEggroll (legacy, Lutris and Heroic).' },
  { id: 'wine-lutris', label: 'Wine-Lutris', kind: 'wine', hint: 'Wine builds maintained by Lutris.' },
  { id: 'wine-builds-kron4ek', label: 'Wine (Kron4ek)', kind: 'wine', hint: 'Vanilla and Staging Wine builds by Kron4ek.' },
  { id: 'wine-bottles', label: 'Wine-Bottles', kind: 'wine', hint: 'Soda, the Wine build used by Bottles.' },
  { id: 'dxvk', label: 'DXVK', kind: 'dxvk', hint: 'Direct3D 9/10/11 to Vulkan translation (Lutris, Bottles).' },
  { id: 'vkd3d-proton', label: 'VKD3D-Proton', kind: 'vkd3d', hint: 'Direct3D 12 to Vulkan translation (Lutris, Bottles).' },
] as const;

const GROUPS: [string[], string][] = [[['proton'], 'Proton'], [['wine'], 'Wine'], [['dxvk', 'vkd3d'], 'Translation']];

const isInstalledName = (name: string, tag: string): boolean => name === tag || name.includes(tag.replace(/^v/, ''));

export const runnersView: View = async (root) => {
  root.innerHTML = `${pageHeader('Runners', 'Install and manage Proton, Wine, DXVK and VKD3D builds for your launchers.', '<button id="refresh" class="btn btn-ghost">Refresh</button>')}
    <section class="card mb-8 p-5">
      <div class="mb-4 flex flex-wrap items-center justify-between gap-3">
        <div id="sources" class="space-y-2">${GROUPS.map(([kinds, title]) => `<div class="flex flex-wrap items-center gap-x-3 gap-y-1.5"><span class="eyebrow w-28 shrink-0">${title}</span><div class="tabs flex-wrap" role="tablist">${SOURCES.filter((s) => kinds.includes(s.kind)).map((s) => `<button class="tab" role="tab" aria-selected="${s === SOURCES[0]}" data-source="${s.id}">${s.label}</button>`).join('')}</div></div>`).join('')}</div>
        <label class="flex items-center gap-2 text-xs text-gray-400">Install to <select id="target" class="field !w-auto !py-1.5 text-xs"></select></label>
      </div>
      <p id="hint" class="mb-3 text-sm text-gray-400"></p>
      <div id="releases">${spinner}</div>
    </section>
    <h2 class="eyebrow mb-3">Installed</h2>
    <div id="dirs">${spinner}</div>`;

  const q = <T extends HTMLElement>(sel: string) => root.querySelector<T>(sel)!;
  let dirs: RunnerDir[] = [];
  let source: (typeof SOURCES)[number] = SOURCES[0];
  const releases = new Map<string, Release[] | string>();

  const renderReleases = () => {
    q('#hint').textContent = source.hint;
    const target = dirs.find((d) => d.path === q<HTMLSelectElement>('#target').value);
    const data = releases.get(source.id);
    if (data === undefined) {
      q('#releases').innerHTML = spinner;
    } else if (typeof data === 'string') {
      q('#releases').innerHTML = errorBox(data);
    } else if (!target) {
      q('#releases').innerHTML = `<p class="py-6 text-center text-sm text-gray-500">No launcher found that can use ${esc(source.label)}.</p>`;
    } else {
      const have = [...target.runners.map((r) => r.name)];
      const isInstalled = (r: Release) => have.some((h) => isInstalledName(h, r.tag));
      const latest = data[0];
      const older = latest ? target.runners.filter((r) => r.name.toLowerCase().startsWith(source.id) && !isInstalledName(r.name, latest.tag)) : [];
      const banner = latest ? `<div class="mb-3 flex flex-wrap items-center gap-3 rounded-xl border border-violet-400/30 bg-violet-500/10 p-3" data-tag="${esc(latest.tag)}">
          <span class="chip !bg-violet-500/25 !text-violet-200">Latest</span>
          <div class="min-w-0 flex-1"><p class="truncate text-sm font-semibold text-white">${esc(latest.tag)}</p><p class="text-xs text-gray-400">${esc(latest.published)} · ${formatSize(latest.size)}${older.length ? ` · installed: ${esc(older.map((r) => r.name).join(', '))}` : ''}</p></div>
          <span class="progress text-xs text-gray-400"></span>
          ${isInstalled(latest) ? '<span class="chip !bg-emerald-500/15 !text-emerald-300">Up to date</span>' : `<button class="btn btn-primary btn-sm" data-install="${esc(latest.tag)}" ${older.length ? `data-replace="${esc(older.map((r) => r.path).join('\n'))}"` : ''}>${older.length ? 'Update' : 'Install latest'}</button>`}
        </div>` : '';
      q('#releases').innerHTML = `${banner}<ul class="max-h-80 divide-y divide-white/5 overflow-y-auto">${data.slice(0, 40).map((r) => `
        <li class="flex items-center gap-3 py-2.5" data-tag="${esc(r.tag)}">
          <div class="min-w-0 flex-1"><p class="truncate text-sm font-medium text-gray-100">${esc(r.tag)}</p><p class="text-xs text-gray-500">${esc(r.published)} · ${formatSize(r.size)}</p></div>
          <span class="progress text-xs text-gray-400"></span>
          ${isInstalled(r) ? '<span class="chip !bg-emerald-500/15 !text-emerald-300">Installed</span>' : `<button class="btn btn-primary btn-sm" data-install="${esc(r.tag)}">Install</button>`}
        </li>`).join('')}</ul>`;
    }
  };

  const renderTargets = () => {
    const targets = dirs.filter((d) => d.kind === source.kind);
    const select = q<HTMLSelectElement>('#target');
    const previous = select.value;
    select.innerHTML = targets.map((d) => `<option value="${esc(d.path)}">${esc(d.label)}${d.flatpak ? ' (Flatpak)' : ''}</option>`).join('');
    if (targets.some((d) => d.path === previous)) select.value = previous;
    select.disabled = !targets.length;
  };

  const loadReleases = async () => {
    renderReleases();
    if (releases.has(source.id)) return;
    const id = source.id;
    try {
      releases.set(id, await runners.releases(id));
    } catch (err) {
      releases.set(id, String(err));
    }
    if (source.id === id) renderReleases();
  };

  const renderDirs = () => {
    const shown = dirs.filter((d) => d.runners.length || d.installable);
    q('#dirs').innerHTML = shown.length
      ? `<div class="grid gap-4 lg:grid-cols-2">${shown.map((d) => `
        <section class="card overflow-hidden">
          <header class="flex items-center gap-3 p-4">
            <div class="min-w-0 flex-1"><h3 class="font-semibold text-white">${esc(d.label)}${d.flatpak ? ' <span class="chip ml-1">Flatpak</span>' : ''}</h3>
              <p class="truncate font-mono text-[11px] text-gray-500">${esc(d.path)}</p></div>
            <span class="chip">${d.runners.length}</span>
          </header>
          ${d.runners.length ? `<ul class="divide-y divide-white/5 border-t border-white/5">${d.runners.map((r) => `
            <li class="flex items-center gap-3 px-4 py-2">
              <span class="min-w-0 flex-1 truncate text-sm text-gray-200">${esc(r.name)}</span>
              <span class="text-xs text-gray-500">${formatSize(r.size)}</span>
              ${d.installable ? `<button class="btn btn-danger btn-sm" data-remove="${esc(r.path)}" data-name="${esc(r.name)}">Remove</button>` : ''}
            </li>`).join('')}</ul>` : ''}
        </section>`).join('')}</div>`
      : '<div class="card p-10 text-center text-sm text-gray-500">No launcher with runners found.</div>';
  };

  const load = async () => {
    try {
      dirs = await runners.list();
      renderTargets();
      renderDirs();
      renderReleases();
    } catch (err) {
      q('#dirs').innerHTML = errorBox(String(err));
    }
  };

  const unlisten = await listen<RunnerProgress>('runner-progress', ({ payload: p }) => {
    const out = root.querySelector<HTMLElement>(`[data-tag="${CSS.escape(p.tag)}"] .progress`);
    if (!out) return;
    out.textContent = p.stage === 'download' ? (p.total ? `${Math.round((p.downloaded / p.total) * 100)}%` : formatSize(p.downloaded)) : p.stage === 'extract' ? 'Extracting…' : '';
  });
  window.addEventListener('hashchange', () => unlisten(), { once: true });

  root.addEventListener('click', async (e) => {
    const el = e.target as HTMLElement;
    const tab = el.closest<HTMLElement>('[data-source]');
    const install = el.closest<HTMLButtonElement>('[data-install]');
    const remove = el.closest<HTMLButtonElement>('[data-remove]');
    if (tab) {
      source = SOURCES.find((s) => s.id === tab.dataset.source)!;
      root.querySelectorAll('[data-source]').forEach((t) => t.setAttribute('aria-selected', String(t === tab)));
      renderTargets();
      await loadReleases();
    } else if (install) {
      const release = (releases.get(source.id) as Release[]).find((r) => r.tag === install.dataset.install)!;
      root.querySelectorAll<HTMLButtonElement>('[data-install]').forEach((b) => (b.disabled = true));
      try {
        await runners.install(source.id, release.tag, release.url, q<HTMLSelectElement>('#target').value);
        const replace = install.dataset.replace?.split('\n').filter(Boolean) ?? [];
        if (replace.length && confirm(`${release.tag} installed. Remove the older version${replace.length > 1 ? 's' : ''}?`)) {
          for (const path of replace) await runners.remove(path);
        }
        toast(`${release.tag} installed.`);
      } catch (err) {
        toast(String(err), 'err', 8000);
      }
      await load();
    } else if (remove) {
      if (!confirm(`Remove ${remove.dataset.name}? This deletes the folder from disk.`)) return;
      try {
        await runners.remove(remove.dataset.remove!);
      } catch (err) {
        toast(String(err), 'err', 8000);
      }
      await load();
    }
  });
  q('#target').addEventListener('change', renderReleases);
  q('#refresh').addEventListener('click', async () => {
    releases.delete(source.id);
    await load();
    await loadReleases();
  });

  await load();
  await loadReleases();
};
