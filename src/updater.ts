import { getVersion } from '@tauri-apps/api/app';
import { check } from '@tauri-apps/plugin-updater';
import { relaunch } from '@tauri-apps/plugin-process';
import { system } from './api';
import { esc, toast } from './ui';

const RELEASES = 'https://penguindb.jangalek.dev/download';

/** Shows the version in the sidebar and offers an in-place update when a newer release exists. */
export const mountUpdater = async (host: HTMLElement): Promise<void> => {
  const version = await getVersion().catch(() => '');
  const flatpak = await system.isFlatpak();
  const render = (html: string) => {
    host.innerHTML = html;
  };
  if (flatpak) {
    render(`<button class="text-xs text-gray-500 hover:text-gray-300" data-download title="Download the latest Flatpak release">v${esc(version)} · Flatpak updates</button>`);
    host.addEventListener('click', (e) => {
      if ((e.target as HTMLElement).closest('[data-download]')) void system.openUrl(RELEASES);
    });
    return;
  }
  if (await system.isCoprBuild()) {
    render(`<span class="text-xs text-gray-500" title="Update PenguinDB through your package manager">v${esc(version)} · DNF updates</span>`);
    return;
  }
  const idle = () => render(`<button class="text-xs text-gray-600 hover:text-gray-400" data-recheck title="Check for updates">v${esc(version)}</button>`);

  const run = async (manual: boolean) => {
    render(`<span class="text-xs text-gray-500">v${esc(version)} · checking…</span>`);
    try {
      const update = await check();
      if (!update) {
        idle();
        if (manual) toast('You are on the latest version.');
        return;
      }
      render(`<div class="space-y-2 rounded-xl border border-violet-400/40 bg-violet-500/10 p-3">
        <p class="text-xs font-semibold text-violet-200">Version ${esc(update.version)} is available</p>
        <button class="btn btn-primary btn-sm w-full" data-install>Update and restart</button>
        <button class="block w-full text-center text-[11px] text-gray-500 hover:text-gray-300" data-notes>All downloads</button></div>`);
      host.querySelector('[data-notes]')!.addEventListener('click', () => void system.openUrl(RELEASES));
      host.querySelector('[data-install]')!.addEventListener('click', async (e) => {
        const button = e.currentTarget as HTMLButtonElement;
        button.disabled = true;
        try {
          let total = 0;
          let done = 0;
          await update.downloadAndInstall((event) => {
            if (event.event === 'Started') total = event.data.contentLength ?? 0;
            if (event.event === 'Progress') {
              done += event.data.chunkLength;
              button.textContent = total ? `Downloading ${Math.round((done / total) * 100)}%` : 'Downloading…';
            }
            if (event.event === 'Finished') button.textContent = 'Installing…';
          });
          await relaunch();
        } catch (err) {
          button.disabled = false;
          button.textContent = 'Update and restart';
          toast(String(err), 'err', 8000);
        }
      });
    } catch (err) {
      idle();
      if (manual) toast(`Update check failed: ${err}`, 'err', 8000);
    }
  };

  idle();
  host.addEventListener('click', (e) => {
    if ((e.target as HTMLElement).closest('[data-recheck]')) void run(true);
  });
  void run(false);
};
