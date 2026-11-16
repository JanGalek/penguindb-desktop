import { icon } from '../icons';
import { launchGame } from '../launch';
import { findMatch, links } from '../matches';
import { pickGame } from './matchDialog';
import { convertFileSrc } from '@tauri-apps/api/core';
import { api, apply, installer, isCustom, runners, GameDetail, system, GameSummary, LauncherInfo, LibraryGame, scanLaunchers } from '../api';
import { CurrentSetup, envLines, parseLaunchOptions, isEmptySetup, launcherSetup, mergeProfile, profileFromCurrent, steamLaunchOptions } from '../env';
import { steamOptionsFor } from '../merge';
import { assignments, profiles } from '../profiles';
import { settings } from '../settings';
import { gameInfo, wireExternalLinks, wireRequirementChecks, wireExtras } from './gameInfo';
import { openReportDialog } from './reportForm';
import { errorBox, esc, playtimeText, ratingBadge, spinner, toast } from '../ui';
import type { View } from './types';

const coverSrc = (cover: string | null): string => (!cover ? '' : cover.startsWith('http') ? cover : convertFileSrc(cover));

const currentCard = (current: CurrentSetup): string => {
  if (isEmptySetup(current)) return '<p class="text-sm text-gray-500">No custom launch settings yet. Anything you apply will be added without touching other options.</p>';
  const row = (label: string, body: string) => `<div><p class="eyebrow mb-1">${label}</p>${body}</div>`;
  const code = (text: string) => `<code class="block overflow-x-auto whitespace-pre rounded-lg bg-black/30 px-3 py-2 font-mono text-xs text-gray-200">${esc(text)}</code>`;
  return `<div class="space-y-3">
    ${current.raw ? row('Launch options', code(current.raw)) : ''}
    ${current.env.length ? row('Environment variables', code(current.env.map(([k, v]) => `${k}=${v}`).join('\n'))) : ''}
    ${current.wrappers.length ? row('Command prefix', code(current.wrappers.join('\n'))) : ''}
    ${current.args.trim() ? row('Arguments', code(current.args)) : ''}
  </div>`;
};

const chosen: Record<string, string> = {};

export const launcherGameView: View = async (root, [kind, id]) => {
  root.innerHTML = `<a href="#/launchers" class="btn btn-ghost btn-sm mb-5">‹ Launchers</a><div id="detail">${spinner}</div>`;
  const box = root.querySelector<HTMLElement>('#detail')!;

  let launcher: LauncherInfo | undefined;
  let game: LibraryGame | undefined;
  let current: CurrentSetup = { raw: null, env: [], wrappers: [], args: '' };
  let match: GameSummary | null = null;
  let detail: GameDetail | null = null;
  let linked: GameDetail[] = [];
  try {
    launcher = (await scanLaunchers()).find((l) => l.kind === kind);
    game = launcher?.games.find((g) => g.id === id);
    if (!launcher || !game) {
      box.innerHTML = errorBox('This game was not found. It may have been removed; try Rescan in Launchers.');
      return;
    }
    const [cur, hit] = await Promise.all([
      apply.readSetup(kind, id).catch(() => current),
      findMatch(kind, id, game.title, !!game.nonsteam).catch(() => null),
    ]);
    current = cur;
    const slugs = links.all(kind, id).map((l) => l.slug);
    if (!slugs.length && hit) slugs.push(hit.slug);
    linked = (await Promise.all(slugs.map((s) => api.game(s).catch(() => null)))).filter((d): d is GameDetail => !!d);
    detail = linked.find((d) => d.slug === chosen[`${kind}:${id}`]) ?? linked[0] ?? null;
    match = detail ?? hit;
  } catch (err) {
    box.innerHTML = errorBox(String(err));
    return;
  }

  const g = game;
  const l = launcher!;
  const title = g.title || match?.title || (kind === 'steam' ? `Steam app ${g.id}` : g.id);
  const canApply = g.installed && (kind === 'lutris' || kind === 'heroic' || isCustom(kind) || (kind === 'steam' && !g.nonsteam));
  const canPlay = g.installed && kind !== 'bottles';
  const list = profiles.load();
  const stored = assignments.load()[`${kind}:${id}`] ?? '';
  const hasPrefix = isCustom(kind) && current.env.some(([k]) => k === 'WINEPREFIX' || k === 'STEAM_COMPAT_DATA_PATH');
  let selected = list.some((p) => p.id === stored) ? stored : '';

  box.innerHTML = `
    <div class="mb-7 flex flex-wrap gap-6">
      ${g.cover ? `<img src="${esc(coverSrc(g.cover))}" alt="" class="h-56 rounded-2xl border border-white/10 shadow-2xl shadow-black/50">` : ''}
      <div class="min-w-0 flex-1 space-y-3">
        <div class="flex items-center gap-2"><span class="chip">${esc(l.name)}${l.flatpak ? ' · Flatpak' : ''}</span>${g.nonsteam ? '<span class="chip">Non-Steam</span>' : ''}<span class="chip">${g.installed ? 'Installed' : 'Not installed'}</span>${playtimeText(g.playtime, g.lastPlayed) ? `<span class="chip" title="Time played">${esc(playtimeText(g.playtime, g.lastPlayed))}</span>` : ''}</div>
        <h1 class="page-title">${esc(title)}</h1>
        <p class="font-mono text-xs text-gray-500">${esc(g.id)}</p>
        <div class="flex flex-wrap items-center gap-3">
          ${match ? `<a href="#/games/${esc(match.slug)}" class="inline-flex items-center gap-2 text-sm text-violet-300 hover:text-violet-200">${ratingBadge(match.rating)} <span>${match.reportCount} reports on PenguinDB ›</span></a>` : '<span class="text-sm text-gray-500">Not in the PenguinDB database</span>'}
          ${g.nonsteam ? '' : `<button class="btn btn-ghost btn-sm" data-match>${match ? 'Change match' : 'Match manually'}</button>`}
          ${!g.nonsteam && links.all(kind, id).length ? '<button class="btn btn-ghost btn-sm" data-unmatch>Unlink</button>' : ''}
        </div>
        <div class="flex gap-2">
          ${match && settings.get().token ? '<button class="btn btn-ghost" data-report>✎ Report</button>' : ''}
          ${canPlay ? `<button class="btn btn-play" data-play>${icon('play', '.8rem')} Play</button>` : ''}
        </div>
      </div>
    </div>
    ${g.nonsteam || linked.length > 1 ? `<section class="card mb-5 space-y-3 p-5">
      <div class="flex items-center justify-between"><h2 class="eyebrow">Games in this entry</h2><button class="btn btn-ghost btn-sm" data-add>+ Add game</button></div>
      ${linked.length ? `<ul class="space-y-2">${linked.map((d) => `<li class="flex items-center gap-3 rounded-xl border p-2 ${d.slug === detail?.slug ? 'border-violet-400/60 bg-violet-500/10' : 'border-white/10 bg-white/[0.03]'}">
        ${d.cover ? `<img src="${esc(d.cover)}" alt="" referrerpolicy="no-referrer" class="h-12 w-9 rounded object-cover">` : ''}
        <button class="min-w-0 flex-1 truncate text-left text-sm text-gray-100 hover:text-white" data-show="${esc(d.slug)}">${esc(d.title)}</button>
        ${ratingBadge(d.rating)}
        ${settings.get().token ? `<button class="btn btn-ghost btn-sm" data-report-slug="${esc(d.slug)}">✎ Report</button>` : ''}
        <button class="btn btn-ghost btn-sm" data-remove-link="${esc(d.slug)}" aria-label="Remove">✕</button></li>`).join('')}</ul>` : '<p class="text-sm text-gray-500">Link every game you start from this entry, for example all Battle.net titles.</p>'}
    </section>` : ''}
    ${hasPrefix ? `<section class="card mb-5 space-y-3 p-5">
      <h2 class="eyebrow">Wine prefix</h2>
      <p class="font-mono text-xs text-gray-500">${esc(current.env.find(([k]) => k === 'WINEPREFIX' || k === 'STEAM_COMPAT_DATA_PATH')?.[1] ?? '')}</p>
      <div class="flex flex-wrap gap-2">
        <button class="btn btn-ghost btn-sm" data-tool="winecfg">winecfg</button>
        <button class="btn btn-ghost btn-sm" data-tool="wineboot">Restart prefix</button>
      </div>
      <form class="flex gap-2" data-tricks><input class="field flex-1" name="verbs" placeholder="winetricks verbs, e.g. vcrun2022 dotnet48 corefonts"><button class="btn btn-primary btn-sm" type="submit">Install</button></form>
    </section>` : ''}
    <div class="grid gap-5 lg:grid-cols-2">
      <section class="card space-y-4 p-5">
        <div class="flex items-center justify-between"><h2 class="eyebrow">Current settings</h2>
          ${isEmptySetup(current) ? '' : '<button class="btn btn-ghost btn-sm" data-save-profile>Save as profile</button>'}</div>
        <div data-current>${currentCard(current)}</div>
      </section>
      <section class="card space-y-4 p-5">
        <h2 class="eyebrow">Apply a profile</h2>
        ${list.length ? `<select class="field" data-profile><option value="">Choose a profile…</option>${list.map((p) => `<option value="${esc(p.id)}" ${p.id === selected ? 'selected' : ''}>${esc(p.name)}</option>`).join('')}</select>` : '<p class="text-sm text-gray-500">No profiles yet. Create one in Environment.</p>'}
        <div data-preview class="space-y-2"></div>
        <div class="flex flex-wrap gap-2">
          <button class="btn btn-ghost" data-copy disabled>Copy</button>
          ${canApply ? `<button class="btn btn-primary" data-apply disabled>Apply</button>${isEmptySetup(current) ? '' : '<button class="btn btn-danger" data-reset>Reset to default</button>'}` : '<span class="text-xs text-gray-500">Applying is available for installed Steam, Lutris and Heroic games.</span>'}
        </div>
        <p class="text-xs text-gray-500">The profile is merged with the current settings: its variables win, everything else is kept. A backup of the original file is saved next to it.</p>
      </section>
    </div>
    ${detail ? `<div class="mt-5">${gameInfo(detail)}</div><section class="card mt-5 space-y-3 p-5" data-reports><h2 class="eyebrow">Community reports</h2><div data-report-list>${spinner}</div></section>` : ''}`;
  wireExternalLinks(box);
  if (detail) {
    void wireRequirementChecks(box, detail.slug);
    void wireExtras(box, detail.slug);
  }

  const q = <T extends HTMLElement>(sel: string) => box.querySelector<T>(sel)!;
  const profile = () => profiles.load().find((p) => p.id === selected);

  const resulting = (): string => {
    const p = profile()!;
    const merged = isEmptySetup(current) ? p : mergeProfile(profileFromCurrent(current), p);
    return kind === 'steam' ? steamLaunchOptions(merged) : envLines(merged) + (launcherSetup(merged).wrappers.length ? `\n\nPrefix: ${launcherSetup(merged).wrappers.join(' ')}` : '') + (merged.args ? `\nArguments: ${merged.args}` : '');
  };

  const renderPreview = () => {
    const p = profile();
    q('[data-preview]').innerHTML = p ? `<p class="eyebrow">Result</p><code class="block max-h-40 overflow-auto whitespace-pre-wrap break-all rounded-lg bg-black/30 px-3 py-2 font-mono text-xs text-gray-200">${esc(resulting())}</code>` : '';
    box.querySelectorAll<HTMLButtonElement>('[data-copy], [data-apply]').forEach((b) => (b.disabled = !p));
  };
  renderPreview();

  box.addEventListener('change', (e) => {
    const sel = (e.target as HTMLElement).closest<HTMLSelectElement>('[data-profile]');
    if (!sel) return;
    selected = sel.value;
    assignments.set(`${kind}:${id}`, selected);
    renderPreview();
  });

  let heroicPaths = new Map<string, { name: string; path: string; proton: boolean }>();
  let reports: Awaited<ReturnType<typeof api.reports>>['reports'] = [];
  const loadReports = async (slug: string) => {
    const host = box.querySelector<HTMLElement>('[data-report-list]');
    if (!host) return;
    try {
      reports = (await api.reports(slug)).reports;
      const norm = (v: string) => v.toLowerCase().replace(/[^a-z0-9]/g, '');
      const dirs = await runners.list().catch(() => []);
      const have = dirs.flatMap((d) => d.runners.map((r) => norm(r.name)));
      const steamTools = kind === 'steam' && !game?.nonsteam ? dirs.filter((d) => d.launcher === 'steam' && d.kind === 'proton').flatMap((d) => d.runners.map((r) => r.name)) : [];
      const heroicTools = kind === 'heroic' ? dirs.filter((d) => d.launcher === 'heroic' && (d.kind === 'proton' || d.kind === 'wine')).flatMap((d) => d.runners.map((r) => ({ name: r.name, path: r.path, proton: d.kind === 'proton' }))) : [];
      heroicPaths = new Map(heroicTools.map((t) => [t.name, t]));
      const lutrisWine = kind === 'lutris' ? dirs.filter((d) => d.launcher === 'lutris' && d.kind === 'wine').flatMap((d) => d.runners.map((r) => r.name)) : [];
      const folderFor = (name: string | null) => (name ? [...lutrisWine, ...steamTools, ...heroicTools.map((t) => t.name)].find((f) => norm(f) === norm(name)) : undefined);
      const runnerChip = (name: string | null) => {
        if (!name) return '';
        const ok = have.some((h) => h === norm(name) || h.includes(norm(name)));
        return `<span class="chip ${ok ? 'text-emerald-300' : 'text-amber-300'}">${ok ? '✓ installed' : 'runner missing'}</span>`;
      };
      host.innerHTML = reports.length ? `<div class="space-y-2">${reports.slice(0, 12).map((r) => `
        <article class="rounded-xl border border-white/10 bg-white/[0.03] p-3">
          <div class="flex flex-wrap items-center gap-2">${ratingBadge(r.rating)}<span class="text-sm text-gray-300">${esc(r.launcher ?? '')}${r.runner ? ' · ' + esc(r.runner) : ''}</span>${runnerChip(r.runner)}
            ${folderFor(r.runner) ? `<button class="btn btn-ghost btn-sm ml-auto" data-use-runner="${esc(folderFor(r.runner)!)}">Use this runner</button>` : ''}
            ${r.launchArgs && canApply ? `<button class="btn btn-primary btn-sm ml-auto" data-try-report="${esc(r.id)}">Try this</button>` : ''}</div>
          <p class="mt-1 text-xs text-gray-500">${[r.distro, r.gpu, r.driver].filter(Boolean).map(esc).join(' · ')}</p>
          ${r.launchArgs ? `<code class="mt-2 block truncate rounded-lg bg-dark-900 px-2.5 py-1.5 font-mono text-xs text-gray-300">${esc(String(r.launchArgs))}</code>` : ''}
          ${r.notes ? `<p class="mt-2 line-clamp-3 text-sm text-gray-300">${esc(r.notes)}</p>` : ''}
        </article>`).join('')}</div>` : '<p class="text-sm text-gray-500">No reports yet.</p>';
    } catch (err) {
      host.innerHTML = errorBox(String(err));
    }
  };

  if (detail) void loadReports(detail.slug);

  const runTool = async (tool: 'winecfg' | 'wineboot' | 'winetricks', verbs: string[] = []) => {
    toast(tool === 'winetricks' ? `Installing ${verbs.join(', ')}… this can take a while.` : `Running ${tool}…`);
    try {
      const code = await installer.tool(current.env, tool, verbs);
      toast(code === 0 || code === null ? `${tool} finished.` : `${tool} exited with code ${code}.`, code ? 'err' : undefined, code ? 8000 : undefined);
    } catch (err) {
      toast(String(err), 'err', 8000);
    }
  };
  box.querySelector<HTMLFormElement>('[data-tricks]')?.addEventListener('submit', (e) => {
    e.preventDefault();
    const input = (e.target as HTMLFormElement).elements.namedItem('verbs') as HTMLInputElement;
    void runTool('winetricks', input.value.split(/\s+/).filter(Boolean));
  });

  box.addEventListener('click', async (e) => {
    const el = e.target as HTMLElement;
    const tool = el.closest<HTMLElement>('[data-tool]')?.dataset.tool;
    if (tool) {
      void runTool(tool as 'winecfg' | 'wineboot');
      return;
    }
    if (el.closest('[data-play]')) {
      await launchGame(kind, id, g.nonsteam, title);
    } else if (el.closest('[data-match]')) {
      const picked = await pickGame(title);
      if (picked) {
        links.set(kind, id, picked);
        launcherGameView(root, [kind, id]);
      }
    } else if (el.closest('[data-add]')) {
      const picked = await pickGame('', 'Add a game to this entry');
      if (picked) {
        links.add(kind, id, picked);
        chosen[`${kind}:${id}`] = picked.slug;
        launcherGameView(root, [kind, id]);
      }
    } else if (el.closest('[data-show]')) {
      chosen[`${kind}:${id}`] = el.closest<HTMLElement>('[data-show]')!.dataset.show!;
      launcherGameView(root, [kind, id]);
    } else if (el.closest('[data-remove-link]')) {
      links.remove(kind, id, el.closest<HTMLElement>('[data-remove-link]')!.dataset.removeLink);
      launcherGameView(root, [kind, id]);
    } else if (el.closest('[data-report-slug]')) {
      const d = linked.find((x) => x.slug === el.closest<HTMLElement>('[data-report-slug]')!.dataset.reportSlug);
      if (d) {
        try {
          openReportDialog({ slug: d.slug, title: d.title, launcher: kind, launchArgs: current.raw || (!isEmptySetup(current) ? steamLaunchOptions(profileFromCurrent(current)) : profile() ? steamLaunchOptions(profile()!) : ''), system: await system.info(), platforms: d.platforms });
        } catch (err) {
          toast(String(err), 'err', 8000);
        }
      }
    } else if (el.closest('[data-unmatch]')) {
      links.remove(kind, id);
      launcherGameView(root, [kind, id]);
    } else if (el.closest('[data-report]') && match) {
      try {
        openReportDialog({ slug: match.slug, title, launcher: kind, launchArgs: current.raw || (!isEmptySetup(current) ? steamLaunchOptions(profileFromCurrent(current)) : profile() ? steamLaunchOptions(profile()!) : ''), system: await system.info(), platforms: detail?.platforms });
      } catch (err) {
        toast(String(err), 'err', 8000);
      }
    } else if (el.closest('[data-use-runner]')) {
      const folder = el.closest<HTMLElement>('[data-use-runner]')!.dataset.useRunner!;
      try {
        if (kind === 'steam') {
          try {
            await apply.steam([{ appid: id, tool: folder }], false);
          } catch (err) {
            if (String(err) !== 'steam_running') throw err;
            if (!confirm('Steam is running. Close Steam, set the compatibility tool and start it again?')) return;
            await apply.steam([{ appid: id, tool: folder }], true);
          }
        } else if (kind === 'heroic') {
          const tool = heroicPaths.get(folder);
          if (!tool) throw new Error('Runner not found');
          await apply.setHeroicRunner(id, tool.path, tool.proton);
        } else {
          await apply.setLutrisRunner(id, folder);
        }
        toast('Runner set for this game.');
      } catch (err) {
        toast(String(err), 'err', 8000);
      }
    } else if (el.closest('[data-try-report]')) {
      const r = reports.find((x) => x.id === el.closest<HTMLElement>('[data-try-report]')!.dataset.tryReport);
      if (!r || !detail) return;
      const all = profiles.load();
      const p = parseLaunchOptions(String(r.launchArgs ?? ''), `${detail.title} (${r.runner ?? r.launcher ?? 'report'})`);
      all.push(p);
      profiles.save(all);
      assignments.set(`${kind}:${id}`, p.id);
      toast('Profile created and selected. Review it, then Apply.');
      await launcherGameView(root, [kind, id]);
    } else if (el.closest('[data-save-profile]')) {
      const all = profiles.load();
      const p = profileFromCurrent(current, `${title} (current)`);
      all.push(p);
      profiles.save(all);
      localStorage.setItem('penguindb.profile.selected', p.id);
      location.hash = '#/environment';
    } else if (el.closest('[data-copy]') && profile()) {
      const btn = el.closest<HTMLElement>('[data-copy]')!;
      try {
        await navigator.clipboard.writeText(resulting());
        btn.textContent = 'Copied';
      } catch {
        btn.textContent = 'Failed';
      }
      setTimeout(() => (btn.textContent = 'Copy'), 1500);
    } else if (el.closest('[data-reset]')) {
      if (!confirm(`Remove all launch options, environment variables and wrappers from ${title}? A backup of the config is saved.`)) return;
      try {
        if (kind === 'steam') {
          try {
            await apply.steam([{ appid: id, options: '' }], false);
          } catch (err) {
            if (String(err) !== 'steam_running') throw err;
            if (!confirm('Steam is running. Close Steam, reset the options and start it again?')) return;
            await apply.steam([{ appid: id, options: '' }], true);
          }
        } else {
          await apply.setup(kind, id, { env: [], wrappers: [], args: '' });
        }
        toast(`Options of ${title} were reset.`);
        current = await apply.readSetup(kind, id).catch(() => current);
        q('[data-current]').innerHTML = currentCard(current);
        el.closest<HTMLElement>('[data-reset]')?.remove();
      } catch (err) {
        toast(String(err), 'err', 8000);
      }
    } else if (el.closest('[data-apply]') && profile()) {
      const btn = el.closest<HTMLButtonElement>('[data-apply]')!;
      const p = profile()!;
      btn.disabled = true;
      try {
        if (kind === 'steam') {
          const options = await steamOptionsFor(id, p);
          try {
            await apply.steam([{ appid: id, options }], false);
          } catch (err) {
            if (String(err) !== 'steam_running') throw err;
            if (!confirm('Steam is running and rewrites its settings when it quits. Close Steam, apply the change and start it again?')) return;
            await apply.steam([{ appid: id, options }], true);
          }
        } else {
          await apply.setup(kind, id, launcherSetup(p));
        }
        toast(`Applied “${p.name}” to ${title}.`);
        current = await apply.readSetup(kind, id).catch(() => current);
        q('[data-current]').innerHTML = currentCard(current);
        renderPreview();
      } catch (err) {
        toast(String(err), 'err', 8000);
      } finally {
        btn.disabled = false;
      }
    }
  });
};
