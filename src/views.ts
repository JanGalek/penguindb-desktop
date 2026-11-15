import { convertFileSrc } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { api, GameSummary, LauncherInfo, LibraryGame, Release, RunnerDir, RunnerProgress, runners, scanLaunchers } from './api';
import { settings } from './settings';
import { errorBox, esc, ratingBadge, spinner } from './ui';

export type View = (root: HTMLElement, params: string[]) => void | Promise<void>;

const card = (g: GameSummary): string => `
  <a href="#/games/${esc(g.slug)}" class="card group flex flex-col overflow-hidden transition-colors hover:border-purple-500/60">
    <div class="aspect-[3/4] bg-dark-800">
      ${g.cover ? `<img src="${esc(g.cover)}" alt="" loading="lazy" class="h-full w-full object-cover transition-transform group-hover:scale-[1.03]">` : ''}
    </div>
    <div class="flex flex-1 flex-col gap-2 p-3">
      <h3 class="line-clamp-2 text-sm font-semibold text-white">${esc(g.title)}</h3>
      <div class="mt-auto flex items-center justify-between">${ratingBadge(g.rating)}<span class="text-xs text-gray-500">${g.reportCount} reports</span></div>
    </div>
  </a>`;

export const gamesView: View = async (root) => {
  root.innerHTML = `
    <header class="mb-6 flex items-end justify-between gap-4">
      <div><h1 class="text-2xl font-bold text-white">Games</h1><p class="text-sm text-gray-400">Search the PenguinDB catalogue and open compatibility reports.</p></div>
      <input id="q" type="search" placeholder="Search games…" class="field max-w-xs">
    </header>
    <div id="results">${spinner}</div>
    <nav id="pager" class="mt-6 flex items-center justify-center gap-3"></nav>`;
  const results = root.querySelector<HTMLElement>('#results')!;
  const pager = root.querySelector<HTMLElement>('#pager')!;
  const input = root.querySelector<HTMLInputElement>('#q')!;
  let page = 1;
  let timer: number | undefined;
  let seq = 0;

  const load = async () => {
    const mine = ++seq;
    results.innerHTML = spinner;
    try {
      const data = await api.searchGames(input.value.trim(), page);
      if (mine !== seq) return;
      results.innerHTML = data.games.length
        ? `<div class="grid grid-cols-[repeat(auto-fill,minmax(10rem,1fr))] gap-4">${data.games.map(card).join('')}</div>`
        : '<p class="py-10 text-center text-sm text-gray-500">No games found.</p>';
      pager.innerHTML = data.pages > 1
        ? `<button class="btn btn-ghost" data-go="-1" ${page <= 1 ? 'disabled' : ''}>‹ Previous</button>
           <span class="text-sm text-gray-400">${data.page} / ${data.pages}</span>
           <button class="btn btn-ghost" data-go="1" ${page >= data.pages ? 'disabled' : ''}>Next ›</button>`
        : '';
    } catch (e) {
      if (mine === seq) results.innerHTML = errorBox(String(e));
    }
  };

  input.addEventListener('input', () => {
    clearTimeout(timer);
    timer = window.setTimeout(() => { page = 1; load(); }, 300);
  });
  pager.addEventListener('click', (e) => {
    const go = (e.target as HTMLElement).closest<HTMLElement>('[data-go]');
    if (go) { page += Number(go.dataset.go); load(); }
  });
  await load();
};

export const gameView: View = async (root, [slug]) => {
  root.innerHTML = `<a href="#/games" class="mb-4 inline-block text-sm text-purple-300 hover:text-purple-200">‹ Games</a><div id="detail">${spinner}</div>`;
  const box = root.querySelector<HTMLElement>('#detail')!;
  try {
    const [game, { reports }] = await Promise.all([api.game(slug), api.reports(slug)]);
    box.innerHTML = `
      <div class="mb-6 flex gap-5">
        ${game.cover ? `<img src="${esc(game.cover)}" alt="" class="h-44 rounded-xl border border-dark-700">` : ''}
        <div class="space-y-3">
          <h1 class="text-2xl font-bold text-white">${esc(game.title)}</h1>
          <div class="flex flex-wrap items-center gap-2">${ratingBadge(game.rating)}
            <span class="text-sm text-gray-400">${game.reportCount} reports</span>
            ${game.anticheat ? `<span class="rounded-full border border-amber-500/40 bg-amber-500/10 px-2.5 py-0.5 text-xs text-amber-300">Anti-cheat: ${esc(game.anticheat)}</span>` : ''}</div>
          <div class="flex flex-wrap gap-2">${game.launchers.map((l) => `<span class="rounded-lg border border-dark-600 bg-dark-800 px-2.5 py-1 font-mono text-xs text-gray-300">${esc(l.type)} · ${esc(l.appId)}</span>`).join('')}</div>
        </div>
      </div>
      <h2 class="mb-3 text-lg font-semibold text-white">Reports</h2>
      <div class="space-y-3">${reports.length ? reports.map((r) => `
        <article class="card p-4">
          <div class="mb-2 flex flex-wrap items-center gap-2">${ratingBadge(r.rating)}
            <span class="text-sm text-gray-300">${esc(r.launcher ?? '')} ${r.runner ? '· ' + esc(r.runner) : ''}</span></div>
          <p class="text-xs text-gray-500">${[r.distro, r.gpu, r.driver].filter(Boolean).map(esc).join(' · ')}</p>
          ${r.notes ? `<p class="mt-2 whitespace-pre-line text-sm text-gray-300">${esc(r.notes)}</p>` : ''}
        </article>`).join('') : '<p class="text-sm text-gray-500">No reports yet.</p>'}</div>`;
  } catch (e) {
    box.innerHTML = errorBox(String(e));
  }
};

const planned = (title: string, text: string, items: string[]): View => (root) => {
  root.innerHTML = `
    <h1 class="mb-1 text-2xl font-bold text-white">${esc(title)}</h1>
    <p class="mb-6 text-sm text-gray-400">${esc(text)}</p>
    <div class="card p-5"><p class="mb-3 text-xs font-semibold uppercase tracking-wider text-purple-300">Planned</p>
      <ul class="list-disc space-y-1.5 pl-5 text-sm text-gray-300">${items.map((i) => `<li>${esc(i)}</li>`).join('')}</ul></div>`;
};

const launcherIcons: Record<string, string> = { steam: '♨', lutris: '🎮', heroic: '🛡', bottles: '🍾' };

const coverSrc = (cover: string | null): string => (!cover ? '' : cover.startsWith('http') ? cover : convertFileSrc(cover));

const gameRow = (l: LauncherInfo, g: LibraryGame): string => `
  <li class="flex items-center gap-3 px-4 py-2" data-launcher="${l.kind}" data-id="${esc(g.id)}" data-title="${esc(g.title)}" data-nonsteam="${g.nonsteam}">
    <div class="h-14 w-10 shrink-0 overflow-hidden rounded-md bg-dark-700">${g.cover ? `<img src="${esc(coverSrc(g.cover))}" loading="lazy" alt="" class="h-full w-full object-cover">` : ''}</div>
    <div class="min-w-0 flex-1">
      <p class="title truncate text-sm text-gray-200">${esc(g.title || (l.kind === 'steam' ? `Steam app ${g.id}` : g.id))}</p>
      ${g.nonsteam ? '<span class="rounded bg-dark-700 px-1.5 py-0.5 text-[10px] font-medium text-gray-400">Non-Steam</span>' : ''}
    </div>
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

export const environmentView = planned('Environment', 'Better management of environment variables and optimisations.', [
  'Reusable environment profiles with validation',
  'One-click toggles such as gamemode, MangoHud, DXVK/VKD3D options, shader cache',
  'Per-game overrides',
]);

export const settingsView: View = (root) => {
  const s = settings.get();
  root.innerHTML = `
    <h1 class="mb-6 text-2xl font-bold text-white">Settings</h1>
    <form id="f" class="card max-w-xl space-y-4 p-5">
      <label class="block space-y-1.5"><span class="text-sm font-medium text-gray-300">PenguinDB server</span>
        <input name="apiUrl" class="field font-mono" value="${esc(s.apiUrl)}"></label>
      <div class="flex items-center gap-3"><button class="btn btn-primary">Save and test</button><span id="status" class="text-sm"></span></div>
    </form>`;
  const status = root.querySelector<HTMLElement>('#status')!;
  root.querySelector('form')!.addEventListener('submit', async (e) => {
    e.preventDefault();
    const apiUrl = String(new FormData(e.target as HTMLFormElement).get('apiUrl')).trim().replace(/\/+$/, '');
    settings.save({ apiUrl });
    status.className = 'text-sm text-gray-400';
    status.textContent = 'Testing…';
    try {
      const r = await api.searchGames('', 1, 1);
      status.className = 'text-sm text-emerald-400';
      status.textContent = `Connected · ${r.total} games`;
    } catch (err) {
      status.className = 'text-sm text-red-400';
      status.textContent = String(err);
    }
  });
};
