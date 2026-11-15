import { api, GameSummary } from '../api';
import { parseLaunchOptions } from '../env';
import { profiles } from '../profiles';
import { errorBox, esc, ratingBadge, spinner } from '../ui';
import type { View } from './types';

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
          ${r.launchArgs ? `<div class="mt-2 flex items-center gap-2"><code class="min-w-0 flex-1 truncate rounded-lg bg-dark-900 px-2.5 py-1.5 font-mono text-xs text-gray-300">${esc(String(r.launchArgs))}</code><button class="btn btn-ghost !px-3 !py-1 text-xs" data-import="${esc(r.id)}">Import as profile</button></div>` : ''}
          ${r.notes ? `<p class="mt-2 whitespace-pre-line text-sm text-gray-300">${esc(r.notes)}</p>` : ''}
        </article>`).join('') : '<p class="text-sm text-gray-500">No reports yet.</p>'}</div>`;
    box.addEventListener('click', (e) => {
      const btn = (e.target as HTMLElement).closest<HTMLElement>('[data-import]');
      const report = btn && reports.find((r) => r.id === btn.dataset.import);
      if (!report?.launchArgs) return;
      const list = profiles.load();
      const p = parseLaunchOptions(String(report.launchArgs), `${game.title} (${report.runner ?? report.launcher ?? 'report'})`);
      list.push(p);
      profiles.save(list);
      localStorage.setItem('penguindb.profile.selected', p.id);
      location.hash = '#/environment';
    });
  } catch (e) {
    box.innerHTML = errorBox(String(e));
  }
};
