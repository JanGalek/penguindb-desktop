import { listen } from '@tauri-apps/api/event';
import { Release, RunnerDir, RunnerProgress, runners } from '../api';
import { errorBox, esc, spinner } from '../ui';
import type { View } from './types';

const formatSize = (bytes: number): string =>
  bytes >= 1 << 30 ? `${(bytes / (1 << 30)).toFixed(1)} GB` : `${Math.max(1, Math.round(bytes / (1 << 20)))} MB`;

export const runnersView: View = async (root) => {
  root.innerHTML = `
    <header class="mb-6 flex items-end justify-between gap-4">
      <div><h1 class="text-2xl font-bold text-white">Runners</h1><p class="text-sm text-gray-400">Proton and Wine builds installed for your launchers.</p></div>
      <button id="refresh" class="btn btn-ghost">Refresh</button>
    </header>
    <div id="notice"></div>
    <section class="card mb-6 p-4">
      <div class="mb-3 flex flex-wrap items-center justify-between gap-3">
        <h2 class="font-semibold text-white">Install GE-Proton</h2>
        <label class="flex items-center gap-2 text-xs text-gray-400">Install to <select id="target" class="field !py-1 text-xs"></select></label>
      </div>
      <div id="releases">${spinner}</div>
    </section>
    <div id="dirs">${spinner}</div>`;

  const q = <T extends HTMLElement>(sel: string) => root.querySelector<T>(sel)!;
  const notice = (html: string) => (q('#notice').innerHTML = html);
  let dirs: RunnerDir[] = [];
  let releases: Release[] = [];

  const renderReleases = () => {
    const target = dirs.find((d) => d.path === q<HTMLSelectElement>('#target').value);
    const have = new Set(target?.runners.map((r) => r.name));
    q('#releases').innerHTML = !target
      ? '<p class="text-sm text-gray-500">No supported launcher found (Steam or Heroic).</p>'
      : `<ul class="divide-y divide-dark-700">${releases.map((r) => `
        <li class="flex items-center gap-3 py-2" data-tag="${esc(r.tag)}">
          <div class="min-w-0 flex-1"><p class="text-sm text-gray-200">${esc(r.tag)}</p><p class="text-xs text-gray-500">${esc(r.published)} · ${formatSize(r.size)}</p></div>
          <span class="progress text-xs text-gray-400"></span>
          ${have.has(r.tag) ? '<span class="text-xs text-emerald-400">Installed</span>' : `<button class="btn btn-primary !px-3 !py-1 text-xs" data-install="${esc(r.tag)}">Install</button>`}
        </li>`).join('')}</ul>`;
  };

  const renderDirs = () => {
    q('#dirs').innerHTML = dirs.length
      ? `<div class="space-y-4">${dirs.map((d) => `
        <section class="card overflow-hidden">
          <header class="flex items-center gap-3 p-4">
            <div class="min-w-0 flex-1"><h2 class="font-semibold text-white">${esc(d.label)}${d.flatpak ? ' <span class="ml-1 rounded bg-dark-700 px-1.5 py-0.5 text-[10px] font-medium text-gray-300">Flatpak</span>' : ''}</h2>
              <p class="truncate font-mono text-xs text-gray-500">${esc(d.path)}</p></div>
            <span class="text-sm text-gray-400">${d.runners.length} installed</span>
          </header>
          ${d.runners.length ? `<ul class="divide-y divide-dark-700 border-t border-dark-700">${d.runners.map((r) => `
            <li class="flex items-center gap-3 px-4 py-2.5">
              <span class="min-w-0 flex-1 truncate text-sm text-gray-200">${esc(r.name)}</span>
              <span class="text-xs text-gray-500">${formatSize(r.size)}</span>
              ${d.installable ? `<button class="btn btn-ghost !px-3 !py-1 text-xs" data-remove="${esc(r.path)}" data-name="${esc(r.name)}">Remove</button>` : ''}
            </li>`).join('')}</ul>` : ''}
        </section>`).join('')}</div>`
      : '<p class="text-sm text-gray-500">No launcher with runners found.</p>';
  };

  const load = async () => {
    try {
      dirs = await runners.list();
      const targets = dirs.filter((d) => d.installable);
      const select = q<HTMLSelectElement>('#target');
      const previous = select.value;
      select.innerHTML = targets.map((d) => `<option value="${esc(d.path)}">${esc(d.label)}${d.flatpak ? ' (Flatpak)' : ''}</option>`).join('');
      if (targets.some((d) => d.path === previous)) select.value = previous;
      renderDirs();
      renderReleases();
    } catch (err) {
      q('#dirs').innerHTML = errorBox(String(err));
    }
  };

  const unlisten = await listen<RunnerProgress>('runner-progress', ({ payload: p }) => {
    const out = root.querySelector<HTMLElement>(`li[data-tag="${CSS.escape(p.tag)}"] .progress`);
    if (!out) return;
    out.textContent = p.stage === 'download' ? (p.total ? `${Math.round((p.downloaded / p.total) * 100)}%` : formatSize(p.downloaded)) : p.stage === 'extract' ? 'Extracting…' : '';
  });
  window.addEventListener('hashchange', () => unlisten(), { once: true });

  root.addEventListener('click', async (e) => {
    const el = e.target as HTMLElement;
    const install = el.closest<HTMLButtonElement>('[data-install]');
    const remove = el.closest<HTMLButtonElement>('[data-remove]');
    if (install) {
      const release = releases.find((r) => r.tag === install.dataset.install)!;
      root.querySelectorAll<HTMLButtonElement>('[data-install]').forEach((b) => (b.disabled = true));
      notice('');
      try {
        await runners.install(release.tag, release.url, q<HTMLSelectElement>('#target').value);
      } catch (err) {
        notice(errorBox(String(err)));
      }
      await load();
    } else if (remove) {
      if (!confirm(`Remove ${remove.dataset.name}? This deletes the folder from disk.`)) return;
      try {
        await runners.remove(remove.dataset.remove!);
      } catch (err) {
        notice(errorBox(String(err)));
      }
      await load();
    }
  });
  q('#target').addEventListener('change', renderReleases);
  q('#refresh').addEventListener('click', load);

  await load();
  try {
    releases = await runners.releases();
    renderReleases();
  } catch (err) {
    q('#releases').innerHTML = errorBox(String(err));
  }
};
