import { listen } from '@tauri-apps/api/event';
import { Release, RunnerDir, RunnerProgress, runners } from '../api';
import { errorBox, esc, pageHeader, spinner, toast } from '../ui';
import { settings } from '../settings';
import { syncRunners } from '../runnerSync';
import { openRunnerMigration, runnerSharing } from '../runnerMigration';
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

const isInstalledName = (name: string, tag: string): boolean => {
  return [tag, tag.replace(/^v/, '')].some((version) => {
    if (!version) return false;
    let at = name.indexOf(version);
    while (at !== -1) {
      const before = name[at - 1];
      const after = name[at + version.length];
      if ((!before || !/[a-zA-Z0-9.]/.test(before)) && (!after || !/[a-zA-Z0-9.]/.test(after))) return true;
      at = name.indexOf(version, at + 1);
    }
    return false;
  });
};
const PAGE_SIZE = 10;

export const runnersView: View = async (root) => {
  root.innerHTML = `<div id="runners-view">${pageHeader('Runners', 'Install and manage Proton, Wine, DXVK and VKD3D builds for your launchers.', '<button id="migration" class="btn btn-ghost">Set up shared runners</button> <button id="refresh" class="btn btn-ghost">Refresh</button>')}
    <section class="card mb-8 p-5">
      <div class="mb-4 flex flex-wrap items-center justify-between gap-3">
        <div id="sources" class="space-y-2">${GROUPS.map(([kinds, title]) => `<div class="flex flex-wrap items-center gap-x-3 gap-y-1.5"><span class="eyebrow w-28 shrink-0">${title}</span><div class="tabs flex-wrap" role="tablist">${SOURCES.filter((s) => kinds.includes(s.kind)).map((s) => `<button class="tab" role="tab" aria-selected="${s === SOURCES[0]}" data-source="${s.id}">${s.label}</button>`).join('')}</div></div>`).join('')}</div>
      </div>
      <div class="mb-4 space-y-2">
        <label class="flex items-center gap-2 text-sm text-gray-200"><input type="checkbox" id="share" class="h-4 w-4 accent-purple-500" ${runnerSharing.enabled() ? 'checked' : ''}> Share with all detected compatible launchers</label>
        <p class="text-xs text-gray-500">Installs one copy in PenguinDB's shared folder and links it into compatible launchers. Existing files are never replaced.</p>
        <label class="flex items-center gap-2 text-sm text-gray-200"><input type="checkbox" id="sync-runners" class="h-4 w-4 accent-purple-500" ${settings.get().syncRunners ? 'checked' : ''}> Sync installed runners to my account</label>
        <p class="text-xs text-gray-500">Updates “My runners” on the website at startup and after every install or removal. Runners you added by hand there are kept.</p>
        <label class="flex items-center gap-2 text-xs text-gray-400"><input type="checkbox" id="flatpak-access" class="h-4 w-4 accent-purple-500"> Allow Flatpak launchers read-only access to the shared folder</label>
        <p class="text-xs text-gray-500">This adds persistent per-user Flatpak permissions for detected compatible launchers. Without it, you may need to grant access manually.</p>
        <label class="flex items-center gap-2 text-xs text-gray-400">Install to <select id="target" class="field !w-auto !py-1.5 text-xs"></select></label>
      </div>
      <p id="hint" class="mb-3 text-sm text-gray-400"></p>
      <p class="mb-3 text-xs text-gray-500">Verify and reinstall download the selected release again. Only versions matched to an available release and the selected folder can be checked. All installed runners and links can be removed below.</p>
      <label class="mb-3 flex items-center gap-2 text-sm text-gray-300"><input type="checkbox" id="installed-only" class="h-4 w-4 accent-purple-500"> Installed versions only</label>
      <div id="releases">${spinner}</div>
    </section>
    <pre id="runner-warnings" class="card mb-4 hidden whitespace-pre-wrap break-words border border-amber-500/40 p-4 text-xs text-amber-300"></pre>
    <h2 class="eyebrow mb-3">Installed</h2>
    <p class="mb-3 text-xs text-gray-500">Detected usage is a lower bound for installed games; some launcher defaults and custom commands cannot be determined. Native Steam games are not assumed to use Proton. Shared copies include linked launchers; Bottles environments are counted separately. Counts include games using separate matching alias copies.</p>
    <pre id="usage-warnings" class="card mb-4 hidden whitespace-pre-wrap break-words border border-amber-500/40 p-4 text-xs text-amber-300"></pre>
    <div id="dirs">${spinner}</div></div>`;

  const view = root.querySelector<HTMLElement>('#runners-view')!;
  const q = <T extends HTMLElement>(sel: string) => view.querySelector<T>(sel)!;
  let dirs: RunnerDir[] = [];
  let usage: Map<string, { games: number; bottles: number; aliasGames: number; aliasFor: string | null }> | null = null;
  let source: (typeof SOURCES)[number] = SOURCES[0];
  const releases = new Map<string, Release[] | string>();
  let page = 1;
  let loadSequence = 0;
  let releaseGeneration = 0;
  let busy = false;
  const setBusy = (value: boolean) => {
    busy = value;
    view.querySelectorAll<HTMLButtonElement>('[data-install], [data-inspect], [data-reinstall], [data-remove]').forEach((button) => { button.disabled = busy; });
  };
  const usageLabel = (path: string) => {
    const count = usage?.get(path);
    if (!count) return 'Usage unavailable';
    const games = count.games + count.aliasGames;
    return `${games} detected game${games === 1 ? '' : 's'}${count.bottles ? ` · ${count.bottles} bottle${count.bottles === 1 ? '' : 's'}` : ''}${count.aliasFor ? ` · alias for ${count.aliasFor}` : ''}`;
  };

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
      const actions = (r: Release) => {
        const matches = target.runners.filter((runner) => !runner.sharedLink && isInstalledName(runner.name, r.tag));
        if (matches.length !== 1) return '<span class="chip !bg-emerald-500/15 !text-emerald-300">Installed</span>';
        const name = esc(matches[0].name);
        const uninstall = matches[0].name === r.tag && target.installable
          ? `<button class="btn btn-danger btn-sm" data-remove="${esc(matches[0].path)}" data-name="${name}" data-shared="${target.launcher === 'shared'}" data-link="false">Uninstall</button>`
          : '';
        return `<span class="text-xs text-gray-400">${esc(usageLabel(matches[0].path))}</span><button class="btn btn-ghost btn-sm" data-inspect="${esc(r.tag)}" data-name="${name}">Verify</button><button class="btn btn-ghost btn-sm" data-reinstall="${esc(r.tag)}" data-name="${name}">Reinstall</button>${uninstall}`;
      };
      const latest = data[0];
      const installedOnly = q<HTMLInputElement>('#installed-only').checked;
      const older = latest ? target.runners.filter((r) => r.name.toLowerCase().startsWith(source.id) && !isInstalledName(r.name, latest.tag)) : [];
      const showLatest = latest && (!installedOnly || isInstalled(latest));
      const banner = showLatest ? `<div class="mb-3 flex flex-wrap items-center gap-3 rounded-xl border border-violet-400/30 bg-violet-500/10 p-3" data-tag="${esc(latest.tag)}">
          <span class="chip !bg-violet-500/25 !text-violet-200">Latest</span>
          <div class="min-w-0 flex-1"><p class="truncate text-sm font-semibold text-white">${esc(latest.tag)}</p><p class="text-xs text-gray-400">${esc(latest.published)} · ${formatSize(latest.size)}${older.length ? ` · installed: ${esc(older.map((r) => r.name).join(', '))}` : ''}</p></div>
          <span class="progress text-xs text-gray-400"></span>
          <button class="btn btn-ghost btn-sm" data-changelog="${esc(latest.tag)}">Changelog</button>
          ${isInstalled(latest) ? actions(latest) : `<button class="btn btn-primary btn-sm" data-install="${esc(latest.tag)}" ${older.length ? `data-replace="${esc(older.map((r) => r.path).join('\n'))}"` : ''}>${older.length ? 'Update' : 'Install latest'}</button>`}
        </div>` : '';
      const filtered = data.slice(1).filter((r) => !installedOnly || isInstalled(r));
      const pages = Math.max(1, Math.ceil(filtered.length / PAGE_SIZE));
      page = Math.min(page, pages);
      q('#releases').innerHTML = `${banner}${!filtered.length && !banner ? '<p class="py-6 text-center text-sm text-gray-500">No matching versions found.</p>' : ''}
        <ul class="divide-y divide-white/5">${filtered.slice((page - 1) * PAGE_SIZE, page * PAGE_SIZE).map((r) => `
        <li class="flex flex-wrap items-center gap-3 py-2.5" data-tag="${esc(r.tag)}">
          <div class="min-w-0 flex-1"><p class="truncate text-sm font-medium text-gray-100">${esc(r.tag)}</p><p class="text-xs text-gray-500">${esc(r.published)} · ${formatSize(r.size)}</p></div>
          <span class="progress text-xs text-gray-400"></span>
          <button class="btn btn-ghost btn-sm" data-changelog="${esc(r.tag)}">Changelog</button>
          ${isInstalled(r) ? actions(r) : `<button class="btn btn-primary btn-sm" data-install="${esc(r.tag)}">Install</button>`}
        </li>`).join('')}</ul>${pages > 1 ? `<div class="mt-4 flex items-center justify-between gap-3">
          <button class="btn btn-ghost btn-sm" data-page="-1" ${page === 1 ? 'disabled' : ''}>‹ Previous</button>
          <span class="text-xs text-gray-400">Page ${page} of ${pages}</span>
          <button class="btn btn-ghost btn-sm" data-page="1" ${page === pages ? 'disabled' : ''}>Next ›</button>
        </div>` : ''}`;
    }
    setBusy(busy);
  };

  const renderTargets = () => {
    const shared = q<HTMLInputElement>('#share').checked;
    const targets = dirs.filter((d) => d.kind === source.kind && (d.launcher === 'shared') === shared);
    const select = q<HTMLSelectElement>('#target');
    const previous = select.value;
    select.innerHTML = targets.map((d) => `<option value="${esc(d.path)}">${esc(d.label)}${d.flatpak ? ' (Flatpak)' : ''}</option>`).join('');
    if (targets.some((d) => d.path === previous)) select.value = previous;
    select.disabled = shared || !targets.length;
    q<HTMLInputElement>('#flatpak-access').disabled = !shared;
  };

  const loadReleases = async () => {
    renderReleases();
    if (releases.has(source.id)) return;
    const id = source.id;
    const generation = releaseGeneration;
    try {
      const result = await runners.releases(id);
      if (generation !== releaseGeneration) return;
      releases.set(id, result);
    } catch (err) {
      if (generation !== releaseGeneration) return;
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
              <span class="text-xs text-gray-400">${esc(usageLabel(r.path))}</span>
              <span class="text-xs text-gray-500">${r.sharedLink ? 'Shared link' : formatSize(r.size)}</span>
              ${d.installable ? `<button class="btn btn-danger btn-sm" data-remove="${esc(r.path)}" data-name="${esc(r.name)}" data-shared="${d.launcher === 'shared'}" data-link="${r.sharedLink}">${r.sharedLink ? 'Remove link' : 'Uninstall'}</button>` : ''}
            </li>`).join('')}</ul>` : ''}
        </section>`).join('')}</div>`
      : '<div class="card p-10 text-center text-sm text-gray-500">No launcher with runners found.</div>';
    setBusy(busy);
  };

  const load = async (force = false) => {
    if (force) runners.clearScanCache();
    const sequence = ++loadSequence;
    try {
      const result = await runners.scan();
      if (sequence !== loadSequence) return;
      dirs = result.dirs;
      usage = result.usage ? new Map(result.usage.runners.map((r) => [r.path, r])) : null;
      const warnings = result.usage?.warnings ?? [result.error];
      q('#usage-warnings').textContent = warnings.join('\n');
      q('#usage-warnings').classList.toggle('hidden', warnings.length === 0);
      renderTargets();
      renderDirs();
      renderReleases();
    } catch (err) {
      if (sequence !== loadSequence) return;
      q('#dirs').innerHTML = errorBox(String(err));
    }
  };

  const unlisten = await listen<RunnerProgress>('runner-progress', ({ payload: p }) => {
    view.querySelectorAll<HTMLElement>(`[data-tag="${CSS.escape(p.tag)}"] .progress`).forEach((out) => {
      out.textContent = p.stage === 'download' ? (p.total ? `${Math.round((p.downloaded / p.total) * 100)}%` : formatSize(p.downloaded)) : p.stage === 'extract' ? 'Extracting / verifying…' : '';
    });
  });
  window.addEventListener('hashchange', () => unlisten(), { once: true });

  view.addEventListener('click', async (e) => {
    const el = e.target as HTMLElement;
    const tab = el.closest<HTMLElement>('[data-source]');
    const install = el.closest<HTMLButtonElement>('[data-install]');
    const inspect = el.closest<HTMLButtonElement>('[data-inspect], [data-reinstall]');
    const remove = el.closest<HTMLButtonElement>('[data-remove]');
    const changelog = el.closest<HTMLButtonElement>('[data-changelog]');
    const pageButton = el.closest<HTMLButtonElement>('[data-page]');
    if (busy && (install || inspect || remove)) return;
    if (tab) {
      source = SOURCES.find((s) => s.id === tab.dataset.source)!;
      page = 1;
      view.querySelectorAll('[data-source]').forEach((t) => t.setAttribute('aria-selected', String(t === tab)));
      renderTargets();
      await loadReleases();
    } else if (pageButton && !pageButton.disabled) {
      page += Number(pageButton.dataset.page);
      renderReleases();
    } else if (changelog) {
      const data = releases.get(source.id);
      const release = Array.isArray(data) ? data.find((r) => r.tag === changelog.dataset.changelog) : undefined;
      if (!release) { toast('Release not found. Refresh and try again.', 'err'); return; }
      const dialog = document.createElement('dialog');
      dialog.className = 'report-dialog';
      const message = release.notes === undefined
        ? 'Changelogs are not available from this API response. Refresh after updating the server.'
        : release.notes || 'No changelog is available for this version.';
      const content = release.notesHtml
        ? `<div class="runner-changelog max-h-[60vh] overflow-y-auto text-sm leading-7 text-gray-300">${release.notesHtml}</div>`
        : `<pre class="whitespace-pre-wrap break-words font-sans text-sm text-gray-200">${esc(message)}</pre>`;
      dialog.innerHTML = `<div class="space-y-4 p-6"><h2 class="page-title !text-xl">Changelog · ${esc(release.tag)}</h2>
        ${release.notesHtml ? '' : '<p class="text-xs text-gray-500">Formatted changelogs require the latest API version.</p>'}
        ${content}
        <button class="btn btn-ghost" data-close>Close</button></div>`;
      dialog.addEventListener('close', () => dialog.remove(), { once: true });
      dialog.addEventListener('keydown', (event) => {
        if (event.key === 'Escape') { event.preventDefault(); dialog.close(); }
      });
      dialog.querySelector<HTMLButtonElement>('[data-close]')!.addEventListener('click', () => dialog.close());
      document.body.append(dialog);
      dialog.showModal();
    } else if (inspect) {
      const reinstall = inspect.dataset.reinstall !== undefined;
      const tag = inspect.dataset.reinstall ?? inspect.dataset.inspect!;
      const release = (releases.get(source.id) as Release[]).find((r) => r.tag === tag)!;
      if (reinstall && !confirm(`Reinstall ${inspect.dataset.name}? Close games and launchers first. The original folder will be kept as a backup.`)) return;
      setBusy(true);
      try {
        const result = await runners.inspect(source.id, tag, release.url, q<HTMLSelectElement>('#target').value, inspect.dataset.name!, reinstall);
        q('#runner-warnings').textContent = `${result.detail}${result.backup ? `\nOriginal backup: ${result.backup}` : ''}`;
        q('#runner-warnings').classList.remove('hidden');
        toast(result.detail, result.matches ? 'ok' : 'err', 8000);
      } catch (err) {
        q('#runner-warnings').textContent = String(err);
        q('#runner-warnings').classList.remove('hidden');
        toast(String(err), 'err', 8000);
      }
      await load(true);
      setBusy(false);
    } else if (install) {
      const release = (releases.get(source.id) as Release[]).find((r) => r.tag === install.dataset.install)!;
      setBusy(true);
      try {
        const shared = q<HTMLInputElement>('#share').checked;
        const outcome = await runners.install(source.id, release.tag, release.url, q<HTMLSelectElement>('#target').value, shared, shared && q<HTMLInputElement>('#flatpak-access').checked);
        toast(shared ? `${release.tag} installed; linked to ${outcome.linked} launcher location${outcome.linked === 1 ? '' : 's'}.` : `${release.tag} installed.`);
        if (outcome.warnings.length) {
          q('#runner-warnings').textContent = outcome.warnings.join('\n');
          q('#runner-warnings').classList.remove('hidden');
        } else {
          q('#runner-warnings').classList.add('hidden');
        }
        const replace = install.dataset.replace?.split('\n').filter(Boolean) ?? [];
        const removalWarning = shared ? ' Their shared folders and links in all detected compatible launchers will be deleted.' : '';
        if (replace.length && confirm(`${release.tag} installed. Remove the older version${replace.length > 1 ? 's' : ''}?${removalWarning}`)) {
          for (const path of replace) await runners.remove(path);
        }
      } catch (err) {
        toast(String(err), 'err', 8000);
      }
      await load(true);
      setBusy(false);
    } else if (remove) {
      const message = remove.dataset.shared === 'true'
        ? `Uninstall the shared runner ${remove.dataset.name} and remove its links in all detected compatible launchers? This permanently deletes the folder from disk. Close games and launchers first.`
        : remove.dataset.link === 'true'
          ? `Remove the link to ${remove.dataset.name} from this launcher? The shared runner and other links will remain.`
          : `Uninstall ${remove.dataset.name}? This permanently deletes the folder from disk. Close games and launchers first.`;
      const detected = usageLabel(remove.dataset.remove!);
      const aliasWarning = usage?.get(remove.dataset.remove!)?.aliasGames
        ? ' This includes games using separate alias copies, which will not be removed.' : '';
      if (!confirm(`${message}\n\n${detected}. Usage may be incomplete.${aliasWarning}`)) return;
      setBusy(true);
      try {
        await runners.remove(remove.dataset.remove!);
      } catch (err) {
        toast(String(err), 'err', 8000);
      }
      await load(true);
      setBusy(false);
    }
  });
  q('#target').addEventListener('change', () => { page = 1; renderReleases(); });
  q('#installed-only').addEventListener('change', () => { page = 1; renderReleases(); });
  const setupSharing = async () => {
    q<HTMLInputElement>('#share').disabled = true;
    try { q<HTMLInputElement>('#share').checked = await openRunnerMigration(); }
    finally { q<HTMLInputElement>('#share').disabled = false; renderTargets(); renderReleases(); await load(true); }
  };
  const disableSharing = async () => {
    const share = q<HTMLInputElement>('#share');
    share.checked = true;
    share.disabled = true;
    const dialog = document.createElement('dialog');
    dialog.className = 'report-dialog';
    dialog.innerHTML = `<div class="space-y-4 p-6"><h2 class="page-title !text-xl">Disable shared runners</h2>
      <p class="text-sm text-gray-300">Keep existing links, or replace each link with an independent copy? The shared folder is kept either way. Close games and launchers before copying.</p>
      <p data-status class="whitespace-pre-wrap text-sm text-amber-300"></p>
      <div class="flex flex-wrap gap-2"><button class="btn btn-primary" data-copy>Copy to launchers</button><button class="btn btn-ghost" data-keep>Keep existing links</button><button class="btn btn-ghost" data-cancel>Cancel</button></div></div>`;
    let working = false;
    const finish = async (disable: boolean) => {
      if (disable) runnerSharing.disable();
      share.checked = runnerSharing.enabled();
      share.disabled = false;
      dialog.close();
      dialog.remove();
      renderTargets(); renderReleases();
      await load(true);
    };
    dialog.addEventListener('cancel', (event) => { event.preventDefault(); if (!working) void finish(false); });
    dialog.addEventListener('click', async (event) => {
      const el = event.target as HTMLElement;
      if (working) return;
      if (el.closest('[data-cancel]')) { await finish(false); return; }
      if (el.closest('[data-keep]')) { await finish(true); return; }
      if (!el.closest('[data-copy]')) return;
      working = true;
      dialog.querySelectorAll<HTMLButtonElement>('button').forEach((button) => { button.disabled = true; });
      const status = dialog.querySelector<HTMLElement>('[data-status]')!;
      status.textContent = 'Copying and verifying runner links. This may take a while; keep the application open.';
      try {
        const result = await runners.separate();
        if (!result.errors.length) { await finish(true); toast(`Created ${result.copied} independent copies.`); return; }
        status.textContent = `Created ${result.copied} copies. Sharing remains enabled; retry or keep the remaining links.\n${result.errors.join('\n')}`;
      } catch (error) { status.textContent = String(error); }
      finally {
        working = false;
        dialog.querySelectorAll<HTMLButtonElement>('button').forEach((button) => { button.disabled = false; });
      }
    });
    document.body.append(dialog);
    dialog.showModal();
  };
  q('#migration').addEventListener('click', () => { void setupSharing(); });
  q<HTMLInputElement>('#sync-runners').addEventListener('change', (e) => {
    settings.save({ ...settings.get(), syncRunners: (e.target as HTMLInputElement).checked });
    void syncRunners();
  });
  q('#share').addEventListener('change', () => {
    if (q<HTMLInputElement>('#share').checked) void setupSharing();
    else void disableSharing();
  });
  q('#refresh').addEventListener('click', async () => {
    releaseGeneration++;
    releases.clear();
    runners.clearReleaseCache();
    await load(true);
    await loadReleases();
  });

  await load();
  await loadReleases();
};
