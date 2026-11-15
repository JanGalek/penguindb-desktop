import { apply } from './api';
import { mergeProfile, Profile, profileFromCurrent, steamLaunchOptions } from './env';

/** Steam keeps one launch-options string per game, so the profile is merged into what the game already has. */
export const steamOptionsFor = async (appid: string, profile: Profile): Promise<string> => {
  const current = await apply.readSetup('steam', appid).catch(() => null);
  return steamLaunchOptions(current?.raw?.trim() ? mergeProfile(profileFromCurrent(current), profile) : profile);
};
