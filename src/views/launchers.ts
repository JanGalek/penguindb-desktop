import { icon } from '../icons';
import { launchGame } from '../launch';
import { findMatch } from '../matches';
import { convertFileSrc } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { apply, auth, custom, isCustom, library, GameSummary, LauncherInfo, LibraryGame, scanLaunchers, SteamStatus } from '../api';
import { envLines, launcherSetup, steamLaunchOptions } from '../env';
import { steamOptionsFor } from '../merge';
import { assignments, profiles } from '../profiles';
import { settings } from '../settings';
import { errorBox, esc, pageHeader, playtimeText, ratingBadge, spinner, toast } from '../ui';
import { editGame, editLauncher, removeGame, removeLauncher } from './customLaunchers';
import type { View } from './types';

let stopListening: (() => void) | undefined;

const launcherIcons: Record<string, string> = { steam: 'steam', lutris: 'gamepad', heroic: 'shield', bottles: 'bottle' };
const kindIcon = (kind: string, size: string): string => icon(launcherIcons[kind] ?? 'puzzle', size);
const PAGE = 90;
const CHUNK = 18;
// Parsed once per grid render instead of once per card.
let snapshot = { profiles: profiles.load(), assignments: assignments.load() };

const coverSrc = (cover: string | null): string => (!cover ? '' : cover.startsWith('http') ? cover : convertFileSrc(cover));

const canApply = (l: LauncherInfo, g: LibraryGame): boolean => g.installed && (l.kind === 'lutris' || l.kind === 'heroic' || isCustom(l.kind) || (l.kind === 'steam' && !g.nonsteam));

const profileControls = (l: LauncherInfo, g: LibraryGame): string => {
  const list = snapshot.profiles;
  const current = snapshot.assignments[`${l.kind}:${g.id}`] ?? '';
  const valid = list.some((p) => p.id === current);
  return `
    <select class="field !py-1.5 text-xs" data-profile title="Environment profile">
      <option value="">No profile</option>${list.map((p) => `<option value="${esc(p.id)}" ${valid && p.id === current ? 'selected' : ''}>${esc(p.name)}</option>`).join('')}
    </select>
    <div class="grid grid-cols-2 gap-2 ${valid ? '' : 'hidden'}" data-actions>
      <button class="btn btn-ghost btn-sm" data-copy-profile>Copy</button>
      ${canApply(l, g) ? '<button class="btn btn-primary btn-sm" data-apply>Apply</button>' : '<span></span>'}
    </div>`;
};

const gameCard = (l: LauncherInfo, g: LibraryGame): string => `
  <li class="card card-hover flex flex-col overflow-hidden" data-launcher="${l.kind}" data-id="${esc(g.id)}" data-title="${esc(g.title)}" data-nonsteam="${g.nonsteam}">
    <div class="cover relative overflow-hidden">
      ${g.cover ? `<img src="${esc(coverSrc(g.cover))}" loading="lazy" alt="" class="h-full w-full object-cover">` : `<div class="grid h-full place-items-center text-4xl opacity-40">${kindIcon(l.kind, '2.2rem')}</div>`}
      <a href="#/launchers/${l.kind}/${encodeURIComponent(g.id)}" class="absolute inset-0" aria-label="Details"></a>
      ${g.nonsteam ? '<span class="chip pointer-events-none absolute left-2 top-2 backdrop-blur">Non-Steam</span>' : ''}
    </div>
    <div class="flex flex-1 flex-col gap-2.5 p-3">
      <a href="#/launchers/${l.kind}/${encodeURIComponent(g.id)}" class="title line-clamp-2 min-h-[2.5rem] text-sm font-semibold leading-snug text-white hover:text-violet-300">${esc(g.title || (l.kind === 'steam' ? `Steam app ${g.id}` : g.id))}</a>
      ${playtimeText(g.playtime, g.lastPlayed) ? `<div class="text-xs text-gray-400" title="Time played">${icon('play', '.65rem')} ${esc(playtimeText(g.playtime, g.lastPlayed))}</div>` : ''}
      <div class="result min-h-5 text-xs text-gray-500"></div>
      ${g.installed && l.kind !== 'bottles' ? `<button class="btn btn-play btn-sm" data-play>${icon('play', '.8rem')} Play</button>${profileControls(l, g)}` : ''}
      ${isCustom(l.kind) ? '<div class="grid grid-cols-2 gap-2"><button class="btn btn-ghost btn-sm" data-edit-game>Edit</button><button class="btn btn-ghost btn-sm" data-remove-game>Remove</button></div>' : ''}
    </div>
  </li>`;

export const launchersView: View = async (root) => {
  root.innerHTML = `<div id="sticky-head" class="sticky -top-8 z-20 -mx-8 -mt-8 bg-[#070a12] px-8 pt-8 pb-1">${pageHeader('Launchers', 'Libraries found on this computer, matched against PenguinDB. Pick a profile and apply it to a game.', `${settings.get().token ? '<button id="sync" class="btn btn-ghost">Sync with account</button>' : ''}<button id="rescan" class="btn btn-ghost">Rescan</button>`)}</div>
    <p id="sync-status" class="mb-3 text-xs text-gray-500"></p>
    <div id="steam-banner"></div>
    <div id="list">${spinner}</div>`;
  const list = root.querySelector<HTMLElement>('#list')!;
  const banner = root.querySelector<HTMLElement>('#steam-banner')!;
  const status = root.querySelector<HTMLElement>('#sync-status')!;
  const showStatus = async () => {
    if (!settings.get().token) return;
    try {
      const counts = (await auth.me()).libraryCounts ?? {};
      const parts = Object.entries(counts).map(([k, n]) => `${k} ${n}`);
      status.textContent = parts.length ? `On your account: ${parts.join(' · ')}` : 'Nothing synced to your account yet.';
    } catch { status.textContent = ''; }
  };
  void showStatus();

  let launchers: LauncherInfo[] = [];
  let kind = '';
  let scope: 'installed' | 'other' = 'installed';
  let query = '';
  let limit = PAGE;
  let steam: SteamStatus | null = null;
  const pending = new Map<string, string>();

  const cache = new Map<string, Promise<GameSummary | null>>();
  let active = 0;
  const queue: (() => void)[] = [];
  const throttled = <T>(fn: () => Promise<T>): Promise<T> =>
    new Promise((resolve, reject) => {
      const run = () => {
        active++;
        fn().then(resolve, reject).finally(() => {
          active--;
          queue.shift()?.();
        });
      };
      active < 4 ? run() : queue.push(run);
    });

  const match = (li: HTMLElement): Promise<GameSummary | null> => {
    const { launcher, id, title, nonsteam } = li.dataset as Record<string, string>;
    const steamApp = launcher === 'steam' && nonsteam !== 'true';
    const key = steamApp ? `steam:${id}` : `${launcher}:${id}:${title}`;
    if (!cache.has(key)) {
      cache.set(key, throttled(() => findMatch(launcher, id, title, nonsteam === 'true')));
    }
    return cache.get(key)!;
  };

  const observer = new IntersectionObserver((entries) => {
    for (const entry of entries) {
      if (!entry.isIntersecting) continue;
      const li = entry.target as HTMLElement;
      observer.unobserve(li);
      const out = li.querySelector<HTMLElement>('.result')!;
      if (li.dataset.launcher === 'bottles') continue;
      out.textContent = 'Matching…';
      match(li).then((g) => {
        if (!g) {
          if (!li.dataset.title) li.classList.add('hidden');
          out.textContent = 'Not in the database';
          return;
        }
        if (!li.dataset.title) li.querySelector('.title')!.textContent = g.title;
        out.innerHTML = `<a href="#/games/${esc(g.slug)}" class="inline-flex items-center gap-2 text-violet-300 hover:text-violet-200">${ratingBadge(g.rating)} <span>${g.reportCount} reports ›</span></a>`;
      }).catch((err) => {
        out.className = 'result min-h-5 text-xs text-red-400';
        out.textContent = String(err);
      });
    }
  }, { rootMargin: '300px' });

  const renderBanner = () => {
    if (kind !== 'steam' || !steam?.installed) {
      banner.innerHTML = '';
      return;
    }
    const n = pending.size;
    banner.innerHTML = steam.manualCloseRequired
      ? `<div class="card mb-5 flex flex-wrap items-center gap-3 !border-amber-500/30 !bg-amber-500/5 p-4">
          <span class="text-xl text-amber-300">${icon('warn', '1.3rem')}</span>
          <div class="min-w-0 flex-1 text-sm"><p class="font-semibold text-amber-200">Steam must be closed manually</p>
            <p class="text-amber-100/70">Flatpak cannot check or restart host Steam. Close Steam before applying changes, then restart it manually. ${n ? `<strong>${n}</strong> change${n > 1 ? 's are' : ' is'} waiting.` : ''}</p></div>
          ${n ? '<button class="btn btn-primary" data-restart>I closed Steam - apply changes</button>' : ''}
        </div>`
      : steam.running
      ? `<div class="card mb-5 flex flex-wrap items-center gap-3 !border-amber-500/30 !bg-amber-500/5 p-4">
          <span class="text-xl text-amber-300">${icon('warn', '1.3rem')}</span>
          <div class="min-w-0 flex-1 text-sm"><p class="font-semibold text-amber-200">Steam is running</p>
            <p class="text-amber-100/70">Steam rewrites its settings when it quits, so launch options are written only while it is closed. ${n ? `<strong>${n}</strong> change${n > 1 ? 's are' : ' is'} waiting.` : 'Apply a profile, then restart Steam.'}</p></div>
          <button class="btn btn-primary" data-restart>${n ? 'Close Steam, apply and restart' : 'Restart Steam'}</button>
        </div>`
      : n
        ? `<div class="card mb-5 flex items-center gap-3 p-4 text-sm text-gray-300"><span>${n} change${n > 1 ? 's' : ''} waiting.</span><button class="btn btn-primary btn-sm" data-restart>Apply now</button></div>`
        : '';
  };

  const refreshSteam = async () => {
    steam = await apply.steamStatus().catch(() => null);
    renderBanner();
  };

  const visibleGames = (l: LauncherInfo): LibraryGame[] => {
    const q = query.trim().toLowerCase();
    return l.games.filter((g) => g.installed === (scope === 'installed') && (!q || g.title.toLowerCase().includes(q) || g.id.toLowerCase().includes(q)));
  };

  let renderToken = 0;
  const renderGrid = () => {
    const l = launchers.find((x) => x.kind === kind);
    const grid = list.querySelector<HTMLElement>('#grid');
    if (!l || !grid) return;
    const token = ++renderToken;
    snapshot = { profiles: profiles.load(), assignments: assignments.load() };
    const games = visibleGames(l);
    if (!games.length) {
      grid.innerHTML = '<div class="card p-10 text-center text-sm text-gray-500">Nothing here.</div>';
      return;
    }
    const shown = games.slice(0, limit);
    grid.innerHTML = '<ul class="grid grid-cols-[repeat(auto-fill,minmax(13.5rem,1fr))] gap-4"></ul><div id="more"></div>';
    const ul = grid.querySelector('ul')!;
    const more = grid.querySelector<HTMLElement>('#more')!;
    let done = 0;
    // Cards go in small batches so the first ones show at once and the window never freezes.
    const next = () => {
      if (token !== renderToken) return;
      const tpl = document.createElement('template');
      tpl.innerHTML = shown.slice(done, done + CHUNK).map((g) => gameCard(l, g)).join('');
      tpl.content.querySelectorAll('li').forEach((li) => observer.observe(li));
      ul.append(tpl.content);
      done += CHUNK;
      if (done < shown.length) requestAnimationFrame(next);
      else if (games.length > limit) more.innerHTML = `<div class="mt-6 text-center"><button class="btn btn-ghost" data-more>Show more (${games.length - limit})</button></div>`;
    };
    next();
  };

  const render = () => {
    if (!launchers.length) {
      list.innerHTML = '<div class="card p-10 text-center text-sm text-gray-500">No launcher found.<br><button class="btn btn-primary mt-4" data-add-launcher>＋ Add a custom launcher</button></div>';
      return;
    }
    if (!launchers.some((l) => l.kind === kind)) kind = (launchers.find((l) => l.root) ?? launchers[0]).kind;
    const l = launchers.find((x) => x.kind === kind)!;
    const installed = l.games.filter((g) => g.installed).length;
    list.innerHTML = `
      <div class="sticky z-10 -mx-8 mb-5 flex flex-wrap items-center gap-3 bg-[#070a12] px-8 py-3" style="top:${root.querySelector<HTMLElement>('#sticky-head')!.offsetHeight - 32}px">
        <div class="tabs" role="tablist">${launchers.map((x) => `<button class="tab" role="tab" aria-selected="${x.kind === kind}" data-kind="${x.kind}" ${x.root ? '' : 'title="Not installed"'}>${kindIcon(x.kind, '1.1rem')} ${esc(x.name)}</button>`).join('')}<button class="tab" data-add-launcher title="Add your own launcher">＋ Custom</button></div>
        <div class="tabs" role="tablist">
          <button class="tab" role="tab" aria-selected="${scope === 'installed'}" data-scope="installed">Installed · ${installed}</button>
          <button class="tab" role="tab" aria-selected="${scope === 'other'}" data-scope="other">Not installed · ${l.games.length - installed}</button>
        </div>
        <input id="q" class="field !w-60" placeholder="Search…" value="${esc(query)}">
        ${isCustom(l.kind) ? '<button class="btn btn-primary btn-sm" data-add-game>＋ Add game</button><button class="btn btn-ghost btn-sm" data-rename-launcher>Rename</button><button class="btn btn-ghost btn-sm" data-remove-launcher>Remove launcher</button>' : ''}
        <span class="ml-auto truncate font-mono text-xs text-gray-500">${esc(l.root ?? 'Not found')}${l.flatpak ? ' · Flatpak' : ''}</span>
      </div>
      ${l.error ? errorBox(l.error) : ''}
      <div id="grid"></div>`;
    renderGrid();
    renderBanner();
  };

  const rowOf = (el: HTMLElement) => el.closest<HTMLElement>('li[data-launcher]');
  const profileOf = (li: HTMLElement) => profiles.load().find((p) => p.id === li.querySelector<HTMLSelectElement>('[data-profile]')!.value);

  const applySteam = async (changes: { appid: string; options: string }[], restart: boolean, steamClosed = false) => {
    try {
      const result = await apply.steam(changes, restart, steamClosed);
      const [, restarted] = result.split(':');
      pending.clear();
      toast(restarted === 'true' ? 'Applied. Steam was restarted.' : 'Launch options written to Steam.');
    } catch (err) {
      if (String(err) !== 'steam_running' && String(err) !== 'steam_closed_required') {
        toast(String(err), 'err', 8000);
        return;
      }
      changes.forEach((c) => pending.set(c.appid, c.options));
      toast(String(err) === 'steam_closed_required' ? 'Close Steam manually, then apply the queued changes.' : 'Steam is running. The change is queued until Steam restarts.', 'ok');
    }
    await refreshSteam();
  };

  list.addEventListener('click', async (e) => {
    const el = e.target as HTMLElement;
    const customOf = async () => (await custom.list()).find((c) => `custom-${c.id}` === kind);
    if (el.closest('[data-add-launcher]')) {
      const id = await editLauncher();
      if (id) {
        kind = `custom-${id}`;
        await load();
      }
      return;
    }
    if (el.closest('[data-add-game]') || el.closest('[data-rename-launcher]') || el.closest('[data-remove-launcher]')) {
      const c = await customOf();
      if (!c) return;
      if (el.closest('[data-add-game]')) {
        if (await editGame(c)) await load();
      } else if (el.closest('[data-rename-launcher]')) {
        if (await editLauncher(c)) await load();
      } else if (await removeLauncher(c)) {
        kind = '';
        await load();
      }
      return;
    }
    const kindBtn = el.closest<HTMLElement>('[data-kind]');
    const scopeBtn = el.closest<HTMLElement>('[data-scope]');
    if (kindBtn?.closest('.tabs')) {
      kind = kindBtn.dataset.kind!;
      limit = PAGE;
      render();
      if (kind === 'steam') await refreshSteam();
      return;
    }
    if (scopeBtn) {
      scope = scopeBtn.dataset.scope as typeof scope;
      limit = PAGE;
      render();
      return;
    }
    if (el.closest('[data-more]')) {
      limit += PAGE;
      renderGrid();
      return;
    }
    const li = rowOf(el);
    if (!li) return;
    if (el.closest('[data-edit-game]') || el.closest('[data-remove-game]')) {
      const c = await customOf();
      const game = c?.games.find((x) => x.id === li.dataset.id);
      if (!c || !game) return;
      if (el.closest('[data-edit-game]') ? await editGame(c, game) : await removeGame(c, game)) await load();
      return;
    }
    if (el.closest('[data-play]')) {
      const { launcher, id, nonsteam } = li.dataset as Record<string, string>;
      await launchGame(launcher, id, nonsteam === 'true', li.dataset.title || id);
      return;
    }
    const profile = profileOf(li);
    if (el.closest('[data-copy-profile]') && profile) {
      const btn = el.closest<HTMLElement>('[data-copy-profile]')!;
      try {
        await navigator.clipboard.writeText(li.dataset.launcher === 'steam' ? steamLaunchOptions(profile) : envLines(profile));
        btn.textContent = 'Copied';
      } catch {
        btn.textContent = 'Failed';
      }
      setTimeout(() => (btn.textContent = 'Copy'), 1500);
    } else if (el.closest('[data-apply]') && profile) {
      const btn = el.closest<HTMLButtonElement>('[data-apply]')!;
      btn.disabled = true;
      const { launcher, id } = li.dataset as Record<string, string>;
      try {
        if (launcher === 'steam') await applySteam([{ appid: id, options: await steamOptionsFor(id, profile) }], false);
        else {
          await apply.setup(launcher, id, launcherSetup(profile));
          toast(`Applied “${profile.name}” to ${li.querySelector('.title')?.textContent}.${isCustom(launcher) ? '' : ` Restart ${launcher === 'lutris' ? 'Lutris' : 'Heroic'} if it is open.`}`);
        }
      } catch (err) {
        toast(String(err), 'err', 8000);
      } finally {
        btn.disabled = false;
      }
    }
  });

  list.addEventListener('change', (e) => {
    const sel = (e.target as HTMLElement).closest<HTMLSelectElement>('[data-profile]');
    const li = sel && rowOf(sel);
    if (!sel || !li) return;
    assignments.set(`${li.dataset.launcher}:${li.dataset.id}`, sel.value);
    li.querySelector('[data-actions]')?.classList.toggle('hidden', !sel.value);
  });

  let timer: number | undefined;
  list.addEventListener('input', (e) => {
    if ((e.target as HTMLElement).id !== 'q') return;
    query = (e.target as HTMLInputElement).value;
    clearTimeout(timer);
    timer = window.setTimeout(() => {
      limit = PAGE;
      renderGrid();
    }, 150);
  });

  banner.addEventListener('click', async (e) => {
    const btn = (e.target as HTMLElement).closest<HTMLButtonElement>('[data-restart]');
    if (!btn) return;
    btn.disabled = true;
    btn.textContent = 'Working…';
    await applySteam([...pending].map(([appid, options]) => ({ appid, options })), !steam?.manualCloseRequired, steam?.manualCloseRequired ?? false);
  });

  list.addEventListener('error', (e) => {
    const img = e.target as HTMLElement;
    if (img.tagName === 'IMG') img.remove();
  }, true);

  const load = async () => {
    list.innerHTML = spinner;
    try {
      launchers = await scanLaunchers();
      render();
      await refreshSteam();
    } catch (err) {
      list.innerHTML = errorBox(String(err));
    }
  };
  const syncIcon = '<svg class="mr-1.5 inline h-4 w-4 animate-spin align-[-3px]" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M21 12a9 9 0 1 1-3-6.7"/><path d="M21 3v6h-6"/></svg>';
  root.querySelector<HTMLButtonElement>('#rescan')!.addEventListener('click', async (e) => {
    const btn = e.currentTarget as HTMLButtonElement;
    const label = btn.innerHTML;
    btn.disabled = true;
    btn.innerHTML = `${syncIcon}Scanning…`;
    try {
      await load();
    } finally {
      btn.disabled = false;
      btn.innerHTML = label;
    }
  });
  const runSync = async (quiet: boolean) => {
    const found = await scanLaunchers();
    let sent = 0;
    const other = new Map<string, { ref: string; title: string; minutes: number; lastPlayed: number }>();
    for (const l of found) {
      const own = l.games.filter((g) => !g.nonsteam && g.title);
      if (l.kind === 'steam') {
        const items = l.games.filter((g) => !g.nonsteam).map((g) => ({ ref: g.id, title: g.title, minutes: g.playtime, lastPlayed: g.lastPlayed }));
        if (items.length) await library.sync('steam', items);
        sent += items.length;
      }
      const rest = l.kind === 'steam' ? l.games.filter((g) => g.nonsteam && g.title) : own;
      for (const g of rest) {
        // The web keeps one entry per title, so the same game in two launchers counts once with the larger time.
        const key = g.title.toLowerCase();
        const prev = other.get(key);
        other.set(key, { ref: `${l.kind}:${g.id}`, title: g.title, minutes: Math.max(prev?.minutes ?? 0, g.playtime), lastPlayed: Math.max(prev?.lastPlayed ?? 0, g.lastPlayed) });
      }
    }
    if (other.size) await library.sync('other', [...other.values()]);
    sent += other.size;
    if (!quiet) toast(`${sent} games synced with your account.`);
    void showStatus();
  };
  root.querySelector<HTMLButtonElement>('#sync')?.addEventListener('click', async (e) => {
    const btn = e.currentTarget as HTMLButtonElement;
    const label = btn.innerHTML;
    btn.disabled = true;
    btn.innerHTML = '<svg class="mr-1.5 inline h-4 w-4 animate-spin align-[-3px]" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M21 12a9 9 0 1 1-3-6.7"/><path d="M21 3v6h-6"/></svg>Syncing…';
    try {
      await runSync(false);
    } catch (err) {
      toast(String(err), 'err', 8000);
    } finally {
      btn.disabled = false;
      btn.innerHTML = label;
    }
  });
  // A custom game that has just closed: its measured time goes to the account right away.
  void listen('game-ended', async () => {
    if (!settings.get().token || !root.isConnected) return;
    try {
      await runSync(true);
      await load();
    } catch {
      // The next manual sync sends it.
    }
  }).then((off) => {
    stopListening?.();
    stopListening = off;
  });
  await load();
};
