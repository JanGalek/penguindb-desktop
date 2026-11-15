export interface Settings {
  apiUrl: string;
  token: string;
  username: string;
}

const KEY = 'penguindb.settings';
const defaults: Settings = { apiUrl: 'https://penguindb.jangalek.dev', token: '', username: '' };

export const settings = {
  get(): Settings {
    try {
      return { ...defaults, ...JSON.parse(localStorage.getItem(KEY) ?? '{}') };
    } catch {
      return defaults;
    }
  },
  save(value: Settings): void {
    localStorage.setItem(KEY, JSON.stringify(value));
  },
};
