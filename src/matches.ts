import { api, GameSummary } from './api';

const KEY = 'penguindb.matches';
type Link = { slug: string; title: string };
type Links = Record<string, Link | Link[]>;

const load = (): Links => {
  try {
    return JSON.parse(localStorage.getItem(KEY) ?? '{}') as Links;
  } catch {
    return {};
  }
};

const save = (all: Links) => localStorage.setItem(KEY, JSON.stringify(all));

/** Games linked to a library entry by hand, keyed by `launcher:id`. One entry (a launcher client) can host many games. */
export const links = {
  all: (kind: string, id: string): Link[] => {
    const v = load()[`${kind}:${id}`];
    return !v ? [] : Array.isArray(v) ? v : [v];
  },
  nativeSnapshot: (): { links: Record<string, Link[]> } => {
    const native: Record<string, Link[]> = {};
    for (const [key, value] of Object.entries(load())) {
      const entries = Array.isArray(value) ? value : [value];
      if (entries.some((entry) => !entry || typeof entry.slug !== 'string' || typeof entry.title !== 'string')) {
        throw new Error(`Manual game links for ${key} are invalid.`);
      }
      if (entries.length) native[key] = entries;
    }
    return { links: native };
  },
  /** Replaces all links with a single game. */
  set: (kind: string, id: string, game: GameSummary) => save({ ...load(), [`${kind}:${id}`]: [{ slug: game.slug, title: game.title }] }),
  add: (kind: string, id: string, game: GameSummary) => {
    const list = links.all(kind, id).filter((l) => l.slug !== game.slug);
    save({ ...load(), [`${kind}:${id}`]: [...list, { slug: game.slug, title: game.title }] });
  },
  /** Removes one game, or every link when no slug is given. */
  remove: (kind: string, id: string, slug?: string) => {
    const all = load();
    const rest = slug ? links.all(kind, id).filter((l) => l.slug !== slug) : [];
    if (rest.length) all[`${kind}:${id}`] = rest;
    else delete all[`${kind}:${id}`];
    save(all);
  },
};

const norm = (s: string): string => s.toLowerCase().replace(/[®™©]/g, '').replace(/[^\p{L}\p{N}]+/gu, ' ').trim();

/** Finds the catalogue game for a library entry: a manual link first, then the Steam id, then an exact title match (a fuzzy guess would pair Battle.net with Battlement). */
export const findMatch = async (kind: string, id: string, title: string, nonsteam: boolean): Promise<GameSummary | null> => {
  const manual = links.all(kind, id)[0];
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
  return games.find((g) => norm(g.title) === wanted) ?? null;
};
