import { convertFileSrc } from '@tauri-apps/api/core';
import { api, GameSummary, LauncherInfo, LibraryGame, scanLaunchers } from '../api';
import { envLines, steamLaunchOptions } from '../env';
import { assignments, profiles } from '../profiles';
import { errorBox, esc, ratingBadge, spinner } from '../ui';
import type { View } from './types';

const launcherIcons: Record<string, string> = { steam: '♨', lutris: '🎮', heroic: '🛡', bottles: '🍾' };

const coverSrc = (cover: string | null): string => (!cover ? '' : cover.startsWith('http') ? cover : convertFileSrc(cover));

const profileCell = (kind: string, id: string): string => {
  const list = profiles.load();
  const current = assignments.load()[`${kind}:${id}`] ?? '';
  const valid = list.some((p) => p.id === current);
  return `<select class="field !w-40 !py-1 text-xs" data-profile title="Environment profile">
      <option value="">No profile</option>${list.map((p) => `<option value="${esc(p.id)}" ${valid && p.id === current ? 'selected' : ''}>${esc(p.name)}</option>`).join('')}</select>
    <button class="btn btn-ghost !px-2 !py-1 text-xs ${valid ? '' : 'hidden'}" data-copy-profile title="${kind === 'steam' ? 'Copy launch options' : 'Copy environment variables'}">Copy</button>`;
};

const gameRow = (l: LauncherInfo, g: LibraryGame): string => `
  <li class="flex items-center gap-3 px-4 py-2" data-launcher="${l.kind}" data-id="${esc(g.id)}" data-title="${esc(g.title)}" data-nonsteam="${g.nonsteam}">
    <div class="h-14 w-10 shrink-0 overflow-hidden rounded-md bg-dark-700">${g.cover ? `<img src="${esc(coverSrc(g.cover))}" loading="lazy" alt="" class="h-full w-full object-cover">` : ''}</div>
    <div class="min-w-0 flex-1">
      <p class="title truncate text-sm text-gray-200">${esc(g.title || (l.kind === 'steam' ? `Steam app ${g.id}` : g.id))}</p>
      ${g.nonsteam ? '<span class="rounded bg-dark-700 px-1.5 py-0.5 text-[10px] font-medium text-gray-400">Non-Steam</span>' : ''}
    </div>
    ${g.installed && l.kind !== 'bottles' ? profileCell(l.kind, g.id) : ''}
    <span class="result text-xs text-gray-500"></span>
  </li>`;

const section = (label: string, l: LauncherInfo, games: LibraryGame[], open: boolean): string =>
  games.length
    ? `<details class="border-t border-dark-700" ${open ? 'open' : ''} data-section>
        <summary class="cursor-pointer select-none px-4 py-2.5 text-xs font-semibold uppercase tracking-wider text-gray-400">${label} (${games.length})</summary>
        <ul class="divide-y divide-dark-700 border-t border-dark-700" ${open ? '' : 'data-lazy'}>${open ? games.map((g) => gameRow(l, g)).join('') : ''}</ul>
      </details>`
    : '';

export const launchersView: View = async (root) => {
  root.innerHTML = `
    <header class="mb-6 flex items-end justify-between gap-4">
      <div><h1 class="text-2xl font-bold text-white">Launchers</h1><p class="text-sm text-gray-400">Libraries found on this computer, matched against the PenguinDB database.</p></div>
      <button id="rescan" class="btn btn-ghost">Rescan</button>
    </header>
    <div id="list">${spinner}</div>`;
  const list = root.querySelector<HTMLElement>('#list')!;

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
    const key = steamApp ? `steam:${id}` : `title:${title}`;
    if (!cache.has(key)) {
      cache.set(key, throttled(async () => {
        if (steamApp) {
          const hit = (await api.lookup('steam', id)).games[0];
          if (hit) return hit;
        }
        return title ? ((await api.searchGames(title, 1, 1)).games[0] ?? null) : null;
      }));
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
        out.innerHTML = `<a href="#/games/${esc(g.slug)}" class="inline-flex items-center gap-2 text-purple-300 hover:text-purple-200">${ratingBadge(g.rating)} ${g.reportCount} reports ›</a>`;
      }).catch((err) => {
        out.className = 'result text-xs text-red-400';
        out.textContent = String(err);
      });
    }
  }, { rootMargin: '200px' });

  const fill = (ul: HTMLElement, l: LauncherInfo, games: LibraryGame[]) => {
    ul.innerHTML = games.map((g) => gameRow(l, g)).join('');
    ul.querySelectorAll('li').forEach((li) => observer.observe(li));
  };

  const render = (launchers: LauncherInfo[]) => {
    list.innerHTML = `<div class="space-y-4">${launchers.map((l, i) => {
      const installed = l.games.filter((g) => g.installed);
      const other = l.games.filter((g) => !g.installed);
      return `
      <details class="card overflow-hidden" data-kind="${l.kind}" ${installed.length && i === 0 ? 'open' : ''}>
        <summary class="flex cursor-pointer list-none items-center gap-3 p-4">
          <span class="grid h-10 w-10 place-items-center rounded-xl bg-purple-600/20 text-lg">${launcherIcons[l.kind]}</span>
          <div class="min-w-0 flex-1"><h2 class="font-semibold text-white">${esc(l.name)}${l.flatpak ? ' <span class="ml-1 rounded bg-dark-700 px-1.5 py-0.5 text-[10px] font-medium text-gray-300">Flatpak</span>' : ''}</h2>
            <p class="truncate font-mono text-xs text-gray-500">${esc(l.root ?? 'Not found')}</p></div>
          <span class="text-sm ${l.root ? 'text-emerald-400' : 'text-gray-500'}">${l.root ? `${installed.length} installed · ${other.length} not installed` : 'Not installed'}</span>
        </summary>
        ${l.error ? `<div class="px-4 pb-4">${errorBox(l.error)}</div>` : ''}
        ${section('Installed', l, installed, true)}
        ${section('Not installed', l, other, false)}
      </details>`;
    }).join('')}</div>`;

    list.querySelectorAll<HTMLElement>('details[data-kind]').forEach((card, i) => {
      const l = launchers[i];
      card.querySelectorAll<HTMLElement>('ul').forEach((ul) => {
        if (ul.hasAttribute('data-lazy')) {
          ul.closest('details')!.addEventListener('toggle', (e) => {
            if ((e.target as HTMLDetailsElement).open && ul.hasAttribute('data-lazy')) {
              ul.removeAttribute('data-lazy');
              fill(ul, l, l.games.filter((g) => !g.installed));
            }
          });
        } else {
          ul.querySelectorAll('li').forEach((li) => observer.observe(li));
        }
      });
    });
  };

  list.addEventListener('change', (e) => {
    const sel = (e.target as HTMLElement).closest<HTMLSelectElement>('[data-profile]');
    const li = sel?.closest<HTMLElement>('li');
    if (!sel || !li) return;
    assignments.set(`${li.dataset.launcher}:${li.dataset.id}`, sel.value);
    li.querySelector('[data-copy-profile]')?.classList.toggle('hidden', !sel.value);
  });

  list.addEventListener('click', async (e) => {
    const btn = (e.target as HTMLElement).closest<HTMLElement>('[data-copy-profile]');
    const li = btn?.closest<HTMLElement>('li');
    if (!btn || !li) return;
    const profile = profiles.load().find((p) => p.id === li.querySelector<HTMLSelectElement>('[data-profile]')!.value);
    if (!profile) return;
    try {
      await navigator.clipboard.writeText(li.dataset.launcher === 'steam' ? steamLaunchOptions(profile) : envLines(profile));
      btn.textContent = 'Copied';
    } catch {
      btn.textContent = 'Copy failed';
    }
    setTimeout(() => (btn.textContent = 'Copy'), 1500);
  });

  list.addEventListener('error', (e) => {
    const img = e.target as HTMLElement;
    if (img.tagName === 'IMG') img.remove();
  }, true);

  const load = async () => {
    list.innerHTML = spinner;
    try {
      render(await scanLaunchers());
    } catch (err) {
      list.innerHTML = errorBox(String(err));
    }
  };
  root.querySelector('#rescan')!.addEventListener('click', load);
  await load();
};
