import { GameDetail, Report, scanLaunchers } from './api';
import { parseLaunchOptions } from './env';
import { links } from './matches';
import { assignments, profiles } from './profiles';
import { esc, toast } from './ui';

const norm = (s: string): string => s.toLowerCase().replace(/[®™©]/g, '').replace(/[^\p{L}\p{N}]+/gu, ' ').trim();

/** Installed library entries that belong to the game: manual links, Steam id or an identical title. */
const findEntries = async (game: GameDetail): Promise<{ kind: string; id: string; title: string; launcher: string }[]> => {
  const steamId = game.launchers.find((l) => l.type === 'steam')?.appId;
  const wanted = norm(game.title);
  return (await scanLaunchers()).flatMap((l) =>
    l.games
      .filter((g) => g.installed && (links.all(l.kind, g.id).some((x) => x.slug === game.slug) || (l.kind === 'steam' && !g.nonsteam && g.id === steamId) || norm(g.title) === wanted))
      .map((g) => ({ kind: l.kind, id: g.id, title: g.title || game.title, launcher: l.name })),
  );
};

type Entry = Awaited<ReturnType<typeof findEntries>>[number];

const chooseEntry = (entries: Entry[]): Promise<Entry | null> =>
  new Promise((resolve) => {
    const dialog = document.createElement('dialog');
    dialog.className = 'report-dialog';
    dialog.innerHTML = `<div class="space-y-3 p-6"><h2 class="page-title !text-xl">Try it on which copy?</h2>${entries.map((e, i) => `<button type="button" data-i="${i}" class="flex w-full items-center justify-between rounded-lg border border-white/10 px-3 py-2 text-left text-sm hover:bg-white/5"><span>${esc(e.title)}</span><span class="chip">${esc(e.launcher)}</span></button>`).join('')}<button type="button" class="btn btn-ghost btn-sm" data-close>Cancel</button></div>`;
    const done = (e: Entry | null) => {
      dialog.close();
      dialog.remove();
      resolve(e);
    };
    dialog.addEventListener('click', (ev) => {
      const t = ev.target as HTMLElement;
      const i = t.closest<HTMLElement>('[data-i]')?.dataset.i;
      if (i !== undefined) done(entries[Number(i)]);
      else if (t === dialog || t.closest('[data-close]')) done(null);
    });
    dialog.addEventListener('cancel', () => done(null));
    document.body.append(dialog);
    dialog.showModal();
  });

/** Turns a report's launch options into a profile, assigns it to the installed game and opens the game. */
export const tryReport = async (game: GameDetail, report: Report): Promise<void> => {
  const entries = await findEntries(game);
  if (!entries.length) {
    toast('No installed copy of this game was found. Link one from the Launchers page first.', 'err', 7000);
    return;
  }
  const entry = entries.length === 1 ? entries[0] : await chooseEntry(entries);
  if (!entry) return;
  const list = profiles.load();
  const profile = parseLaunchOptions(String(report.launchArgs ?? ''), `${game.title} (${report.runner ?? report.launcher ?? 'report'})`);
  list.push(profile);
  profiles.save(list);
  assignments.set(`${entry.kind}:${entry.id}`, profile.id);
  location.hash = `#/launchers/${encodeURIComponent(entry.kind)}/${encodeURIComponent(entry.id)}`;
};
