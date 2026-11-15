import { icon } from '../icons';
import { api, GameSummary, LauncherInfo, scanLaunchers } from '../api';
import { profiles } from '../profiles';
import { settings } from '../settings';
import { esc, spinner } from '../ui';
import { gameCard } from './games';
import type { View } from './types';

const tile = (href: string, title: string, text: string, emoji: string): string => `
  <a href="${href}" class="card card-hover flex items-start gap-4 p-5">
    <span class="grid h-11 w-11 shrink-0 place-items-center rounded-xl bg-violet-500/15 text-xl">${emoji}</span>
    <span><span class="block text-sm font-semibold text-white">${esc(title)}</span><span class="mt-1 block text-xs leading-relaxed text-gray-400">${esc(text)}</span></span>
  </a>`;

const stat = (value: string, label: string): string =>
  `<div class="card px-5 py-4"><p class="text-2xl font-bold text-white">${esc(value)}</p><p class="mt-1 text-xs text-gray-500">${esc(label)}</p></div>`;

export const homeView: View = async (root) => {
  const { username } = settings.get();
  root.innerHTML = `
    <section class="relative mb-8 overflow-hidden rounded-3xl border border-white/10 bg-gradient-to-br from-violet-600/25 via-purple-900/20 to-transparent p-8">
      <p class="eyebrow mb-2">PenguinDB Desktop</p>
      <h1 class="text-3xl font-bold text-white">${username ? `Welcome back, ${esc(username)}` : 'Linux gaming, set up right'}</h1>
      <p class="mt-3 max-w-2xl text-sm leading-relaxed text-gray-300">Pick the settings that worked for other players, apply them to your Steam, Lutris or Heroic games, manage runners and share your own results.</p>
      <div class="mt-5 flex flex-wrap gap-3">
        <a href="#/launchers" class="btn btn-primary">Open my library</a>
        <a href="#/games" class="btn btn-ghost">Browse the catalogue</a>
        ${username ? '' : '<a href="#/settings" class="btn btn-ghost">Sign in</a>'}
      </div>
    </section>
    <div id="stats" class="mb-8 grid grid-cols-2 gap-4 lg:grid-cols-4">${spinner}</div>
    <div class="mb-8 grid gap-4 md:grid-cols-2 xl:grid-cols-4">
      ${tile('#/launchers', 'Launchers', 'Apply a profile to a game, see what is already configured and start it.', icon('rocket', '1.4rem'))}
      ${tile('#/runners', 'Runners', 'Install GE-Proton, DXVK and VKD3D-Proton into your launchers.', icon('play', '1.2rem'))}
      ${tile('#/environment', 'Environment', 'Build env variable profiles and toggle performance features.', icon('cog', '1.4rem'))}
      ${tile('#/games', 'Compatibility reports', 'Read reports from the community and add your own.', icon('note', '1.4rem'))}
    </div>
    <h2 class="eyebrow mb-3">Most reported games</h2>
    <div id="catalogue">${spinner}</div>`;

  const stats = root.querySelector<HTMLElement>('#stats')!;
  const catalogue = root.querySelector<HTMLElement>('#catalogue')!;

  const [launchers, catalog] = await Promise.allSettled([scanLaunchers(), api.searchGames('', 1, 6, 'popular')]);

  const libs: LauncherInfo[] = launchers.status === 'fulfilled' ? launchers.value : [];
  const found = libs.filter((l) => l.root);
  const installed = found.reduce((n, l) => n + l.games.filter((g) => g.installed).length, 0);
  const total = found.reduce((n, l) => n + l.games.length, 0);
  stats.innerHTML = [
    stat(String(found.length), found.length === 1 ? 'launcher detected' : 'launchers detected'),
    stat(String(installed), `installed games (of ${total})`),
    stat(String(profiles.load().length), 'env profiles'),
    stat(catalog.status === 'fulfilled' ? catalog.value.total.toLocaleString('en') : '–', 'base games in PenguinDB (without DLC and mods)'),
  ].join('');

  if (catalog.status === 'fulfilled') {
    const games: GameSummary[] = catalog.value.games;
    catalogue.innerHTML = games.length
      ? `<div class="grid grid-cols-[repeat(auto-fill,minmax(10rem,1fr))] gap-4">${games.map(gameCard).join('')}</div>`
      : '<p class="text-sm text-gray-500">The catalogue is empty.</p>';
  } else {
    catalogue.innerHTML = `<p class="text-sm text-red-400">${esc(String(catalog.reason))}</p>`;
  }
};
