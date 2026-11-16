import { apply } from './api';
import { toast } from './ui';

/** Starts a game; when native and Flatpak Steam run side by side it explains the clash and offers to close the Flatpak one. */
export const launchGame = async (launcher: string, id: string, nonsteam: boolean, title: string): Promise<void> => {
  try {
    await apply.launch(launcher, id, nonsteam);
    toast(`Starting ${title}…`);
  } catch (err) {
    if (String(err) !== 'steam_conflict') {
      toast(String(err), 'err', 8000);
      return;
    }
    const close = confirm(
      'Both the native Steam and the Flatpak Steam are running. They share one Steam folder, and together they can leave the native client unresponsive, so the game would not start.\n\nClose the Flatpak Steam and start the game?',
    );
    if (!close) return;
    try {
      await apply.stopFlatpakSteam();
      await new Promise((r) => setTimeout(r, 1500));
      await apply.launch(launcher, id, nonsteam);
      toast(`Starting ${title}…`);
    } catch (e) {
      toast(String(e), 'err', 8000);
    }
  }
};
