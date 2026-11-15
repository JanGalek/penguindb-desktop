import { api, GameSummary } from './api';

const KEY = 'penguindb.matches';
type Links = Record<string, { slug: string; title: string }>;

const load = (): Links => {
  try {
    return JSON.parse(localStorage.getItem(KEY) ?? '{}') as Links;
  } catch {
    return {};
  }
};

/** Games linked to the catalogue by hand, keyed by `launcher:id`. */
export const links = {
  get: (kind: string, id: string) => load()[`${kind}:${id}`] ?? null,
  set: (kind: string, id: string, game: GameSummary) => localStorage.setItem(KEY, JSON.stringify({ ...load(), [`${kind}:${id}`]: { slug: game.slug, title: game.title } })),
  remove: (kind: string, id: string) => {
    const all = load();
    delete all[`${kind}:${id}`];
    localStorage.setItem(KEY, JSON.stringify(all));
  },
};

const norm = (s: string): string => s.toLowerCase().replace(/[®™©]/g, '').replace(/[^\p{L}\p{N}]+/gu, ' ').trim();

/** Finds the catalogue game for a library entry: a manual link first, then the Steam id, then the best title match. */
export const findMatch = async (kind: string, id: string, title: string, nonsteam: boolean): Promise<GameSummary | null> => {
  const manual = links.get(kind, id);
  if (manual) {
    const hit = (await api.searchGames(manual.title, 1, 10)).games.find((g) => g.slug === manual.slug);
    return hit ?? ({ slug: manual.slug, title: manual.title, rating: null, reportCount: 0 } as GameSummary);
  }
  if (kind === 'steam' && !nonsteam) {
    const found = (await api.lookup('steam', id)).games[0];
    if (found) return found;
  }
  if (!title) return null;
  const games = (await api.searchGames(title, 1, 8)).games;
  const wanted = norm(title);
  return games.find((g) => norm(g.title) === wanted) ?? games[0] ?? null;
};
