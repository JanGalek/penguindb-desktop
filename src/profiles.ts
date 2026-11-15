import { Profile, newProfile } from './env';

const KEY = 'penguindb.profiles';

export const profiles = {
  load(): Profile[] {
    try {
      const list = JSON.parse(localStorage.getItem(KEY) ?? '[]');
      return Array.isArray(list) ? list : [];
    } catch {
      return [];
    }
  },
  save(list: Profile[]): void {
    localStorage.setItem(KEY, JSON.stringify(list));
  },
  create(list: Profile[], name?: string): Profile {
    const profile = newProfile(name);
    list.push(profile);
    this.save(list);
    return profile;
  },
};

const ASSIGN_KEY = 'penguindb.assignments';

/** Maps "launcher:gameId" to a profile id. */
export const assignments = {
  load(): Record<string, string> {
    try {
      const v = JSON.parse(localStorage.getItem(ASSIGN_KEY) ?? '{}');
      return v && typeof v === 'object' && !Array.isArray(v) ? v : {};
    } catch {
      return {};
    }
  },
  set(key: string, profileId: string): void {
    const all = this.load();
    if (profileId) all[key] = profileId;
    else delete all[key];
    localStorage.setItem(ASSIGN_KEY, JSON.stringify(all));
  },
};
