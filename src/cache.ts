const PREFIX = 'penguindb.cache.v2:';
const HOUR = 60 * 60 * 1000;

interface Entry<T> {
  t: number;
  v: T;
}

const keys = (): string[] => Object.keys(localStorage).filter((k) => k.startsWith(PREFIX));

export const cache = {
  /** Fresh entry if younger than ttl; with `stale` also returns an expired one (for offline use). */
  read<T>(key: string, ttl: number, stale = false): T | undefined {
    try {
      const raw = localStorage.getItem(PREFIX + key);
      if (!raw) return undefined;
      const e = JSON.parse(raw) as Entry<T>;
      return stale || Date.now() - e.t < ttl ? e.v : undefined;
    } catch {
      return undefined;
    }
  },
  write<T>(key: string, value: T): void {
    try {
      localStorage.setItem(PREFIX + key, JSON.stringify({ t: Date.now(), v: value }));
    } catch {
      cache.clear();
    }
  },
  /** Removes entries whose key contains the fragment. */
  forget(fragment: string): void {
    keys().filter((k) => k.includes(fragment)).forEach((k) => localStorage.removeItem(k));
  },
  clear(): void {
    keys().forEach((k) => localStorage.removeItem(k));
  },
  stats(): { entries: number; bytes: number } {
    const all = keys();
    return { entries: all.length, bytes: all.reduce((n, k) => n + k.length + (localStorage.getItem(k)?.length ?? 0), 0) * 2 };
  },
  ttl: HOUR,
};
