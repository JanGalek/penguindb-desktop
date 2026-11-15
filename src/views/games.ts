import { api, GameSummary } from '../api';
import { parseLaunchOptions } from '../env';
import { profiles } from '../profiles';
import { gameInfo, wireExternalLinks, wireRequirementChecks, wireExtras } from './gameInfo';
import { tryReport } from '../tryReport';
import { errorBox, esc, pageHeader, ratingBadge, spinner, toast, winetricksVerbs } from '../ui';
import type { View } from './types';

export const gameCard = (g: GameSummary): string => `
  <a href="#/games/${esc(g.slug)}" class="card card-hover group flex flex-col overflow-hidden">
    <div class="aspect-[3/4] shrink-0 overflow-hidden bg-dark-800">
      ${g.cover ? `<img src="${esc(g.cover)}" alt="" loading="lazy" class="h-full w-full object-cover transition-transform group-hover:scale-[1.03]">` : `<div class="grid h-full w-full place-items-center bg-gradient-to-br from-violet-500/10 to-transparent text-4xl font-bold text-white/15">${esc(g.title.slice(0, 1).toUpperCase())}</div>`}
    </div>
    <div class="flex flex-1 flex-col gap-2 p-3">
      <h3 class="line-clamp-2 text-sm font-semibold text-white">${esc(g.title)}</h3>
      <div class="mt-auto flex flex-wrap items-center gap-x-2 gap-y-1">${ratingBadge(g.rating)}<span class="whitespace-nowrap text-xs text-gray-500">${g.reportCount} reports</span></div>
    </div>
  </a>`;

const SORTS: Record<string, string> = { relevance: 'Best match', title: 'Title A–Z', popular: 'Most reports', rating: 'Best rated', newest: 'Newly added', liked: 'Most liked' };

export const gamesView: View = async (root) => {
  root.innerHTML = `
    ${pageHeader('Games', 'Search the PenguinDB catalogue and open compatibility reports.', `<div class="flex gap-2"><input id="q" type="search" placeholder="Search games…" class="field !w-64"><select id="sort" class="field !w-40" title="Sort">${Object.entries(SORTS).map(([v, l]) => `<option value="${v}">${l}</option>`).join('')}</select></div>`)}
    <div id="results">${spinner}</div>
    <nav id="pager" class="mt-6 flex items-center justify-center gap-3"></nav>`;
  const results = root.querySelector<HTMLElement>('#results')!;
  const pager = root.querySelector<HTMLElement>('#pager')!;
  const input = root.querySelector<HTMLInputElement>('#q')!;
  const sort = root.querySelector<HTMLSelectElement>('#sort')!;
  let page = 1;
  let timer: number | undefined;
  let seq = 0;

  const load = async () => {
    const mine = ++seq;
    results.innerHTML = spinner;
    try {
      const data = await api.searchGames(input.value.trim(), page, 24, sort.value);
      if (mine !== seq) return;
      results.innerHTML = data.games.length
        ? `<div class="grid grid-cols-[repeat(auto-fill,minmax(10rem,1fr))] gap-4">${data.games.map(gameCard).join('')}</div>`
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
  sort.addEventListener('change', () => { page = 1; load(); });
  pager.addEventListener('click', (e) => {
    const go = (e.target as HTMLElement).closest<HTMLElement>('[data-go]');
    if (go) { page += Number(go.dataset.go); load(); }
  });
  await load();
};

export const gameView: View = async (root, [slug]) => {
  root.innerHTML = `<a href="#/games" class="btn btn-ghost btn-sm mb-5">‹ Games</a><div id="detail">${spinner}</div>`;
  const box = root.querySelector<HTMLElement>('#detail')!;
  try {
    const [game, { reports }] = await Promise.all([api.game(slug), api.reports(slug)]);
    box.innerHTML = `
      <div class="mb-6 flex gap-5">
        ${game.cover ? `<img src="${esc(game.cover)}" alt="" class="h-52 rounded-2xl border border-white/10 shadow-2xl shadow-black/50">` : ''}
        <div class="space-y-3">
          <h1 class="page-title">${esc(game.title)}</h1>
          <div class="flex flex-wrap items-center gap-2">${ratingBadge(game.rating)}
            <span class="text-sm text-gray-400">${game.reportCount} reports</span>
            ${game.anticheat ? `<span class="rounded-full border border-amber-500/40 bg-amber-500/10 px-2.5 py-0.5 text-xs text-amber-300">Anti-cheat: ${esc(game.anticheat)}</span>` : ''}</div>
          <div class="flex flex-wrap gap-2">${game.launchers.map((l) => `<span class="rounded-lg border border-dark-600 bg-dark-800 px-2.5 py-1 font-mono text-xs text-gray-300">${esc(l.type)} · ${esc(l.appId)}</span>`).join('')}</div>
        </div>
      </div>
      <div class="mb-7">${gameInfo(game)}</div>
      <h2 class="eyebrow mb-3">Reports</h2>
      <div class="space-y-3">${reports.length ? reports.map((r) => `
        <article class="card p-4">
          <div class="mb-2 flex flex-wrap items-center gap-2">${ratingBadge(r.rating)}
            <span class="text-sm text-gray-300">${esc(r.launcher ?? '')} ${r.runner ? '· ' + esc(r.runner) : ''}</span></div>
          <p class="text-xs text-gray-500">${[r.distro, r.gpu, r.driver].filter(Boolean).map(esc).join(' · ')}</p>
          ${r.launchArgs ? `<div class="mt-2 flex items-center gap-2"><code class="min-w-0 flex-1 truncate rounded-lg bg-dark-900 px-2.5 py-1.5 font-mono text-xs text-gray-300">${esc(String(r.launchArgs))}</code><button class="btn btn-ghost btn-sm" data-import="${esc(r.id)}">Import as profile</button><button class="btn btn-primary btn-sm" data-try="${esc(r.id)}">Try this</button></div>` : ''}
          ${winetricksVerbs(r.winetricks).length ? `<div class="mt-2 flex flex-wrap items-center gap-1.5"><span class="eyebrow mr-1">Winetricks</span>${winetricksVerbs(r.winetricks).map((v) => `<span class="chip font-mono">${esc(v)}</span>`).join('')}<button class="btn btn-ghost btn-sm" data-winetricks="${esc(r.id)}">Copy command</button></div>` : ''}
          ${r.notes ? `<p class="mt-2 whitespace-pre-line text-sm text-gray-300">${esc(r.notes)}</p>` : ''}
        </article>`).join('') : '<p class="text-sm text-gray-500">No reports yet.</p>'}</div>`;
    wireExternalLinks(box);
    void wireRequirementChecks(box, game.slug);
    void wireExtras(box, game.slug);
    box.addEventListener('click', (e) => {
      const tr = (e.target as HTMLElement).closest<HTMLElement>('[data-try]');
      if (tr) {
        const rep = reports.find((r) => r.id === tr.dataset.try);
        if (rep) tryReport(game, rep).catch((err) => toast(String(err), 'err', 8000));
        return;
      }
      const wt = (e.target as HTMLElement).closest<HTMLElement>('[data-winetricks]');
      if (wt) {
        const verbs = winetricksVerbs(reports.find((r) => r.id === wt.dataset.winetricks)?.winetricks);
        navigator.clipboard.writeText(`winetricks ${verbs.join(' ')}`).then(() => toast('Command copied')).catch((err) => toast(String(err), 'err'));
        return;
      }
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
