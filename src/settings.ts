export interface Settings {
  apiUrl: string;
  token: string;
  username: string;
  /** Saved system (on the website) that is kept up to date with this computer. */
  syncSystemId: string;
  /** Installed runners are kept in the website's "My runners" presets. */
  syncRunners: boolean;
}

const KEY = 'penguindb.settings';
const defaults: Settings = { apiUrl: 'https://penguindb.jangalek.dev', token: '', username: '', syncSystemId: '', syncRunners: false };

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
