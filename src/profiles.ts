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
