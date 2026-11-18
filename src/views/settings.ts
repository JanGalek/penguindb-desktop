import { cache } from '../cache';
import { api, auth, backup, feedback, runners, system } from '../api';
import { backupNow, restoreBackup } from '../backup';
import { getVersion } from '@tauri-apps/api/app';
import { choosePath } from '../folderPicker';
import { tail } from '../log';
import { settings } from '../settings';
import { DRAFT_KEY, avatarHtml, esc, pageHeader, toast } from '../ui';
import type { View } from './types';

export const settingsView: View = (root) => {
  const render = () => {
    const s = settings.get();
    const draft = sessionStorage.getItem(DRAFT_KEY) ?? '';
    root.innerHTML = `${pageHeader('Settings', 'Your PenguinDB account and local data.')}
      <div class="grid max-w-4xl gap-5 lg:grid-cols-2">
        ${import.meta.env.DEV ? `<form id="server" class="card space-y-4 p-5">
          <h2 class="eyebrow">Server</h2>
          <label class="block space-y-1.5"><span class="text-sm font-medium text-gray-300">PenguinDB address</span>
            <input name="apiUrl" class="field font-mono" value="${esc(s.apiUrl)}"></label>
          <div class="flex items-center gap-3"><button class="btn btn-primary">Save and test</button><span id="status" class="text-sm"></span></div>
        </form>` : ''}
        ${s.token ? `
        <section class="card space-y-4 p-5">
          <h2 class="eyebrow">Account</h2>
          <div class="flex items-center gap-3">
            <span id="avatar" class="shrink-0">${avatarHtml(undefined, s.username)}</span>
            <div><p class="font-semibold text-white">${esc(s.username)}</p><p id="counts" class="text-xs text-gray-500">Signed in</p></div>
          </div>
          <button id="logout" class="btn btn-danger">Sign out</button>
        </section>` : `
        <form id="login" class="card space-y-4 p-5">
          <h2 class="eyebrow">Sign in</h2>
          <label class="block space-y-1.5"><span class="text-sm font-medium text-gray-300">E-mail</span><input name="email" type="email" required class="field" autocomplete="username"></label>
          <label class="block space-y-1.5"><span class="text-sm font-medium text-gray-300">Password</span><input name="password" type="password" required class="field" autocomplete="current-password"></label>
          <label id="totp" class="hidden space-y-1.5"><span class="text-sm font-medium text-gray-300">Two-factor code</span><input name="totp" inputmode="numeric" class="field font-mono" autocomplete="one-time-code"></label>
          <div class="flex items-center gap-3"><button class="btn btn-primary">Sign in</button><span id="login-status" class="text-sm text-red-400"></span></div>
        </form>`}
        ${s.token ? `<form id="feedback" class="card space-y-3 p-5 lg:col-span-2">
          <h2 class="eyebrow">Report a problem</h2>
          <div class="grid gap-3 sm:grid-cols-[12rem_1fr]">
            <select name="type" class="field"><option value="bug">Bug in the app</option><option value="other">Other</option></select>
            <textarea name="message" required minlength="10" maxlength="1500" rows="4" class="field" placeholder="What happened? What did you expect?">${esc(draft)}</textarea>
          </div>
          <label class="flex items-center gap-2 text-sm text-gray-400"><input type="checkbox" name="diag" checked> Attach app version, system info and recent app log</label>
          <div class="flex items-center gap-3"><button class="btn btn-primary">Send report</button><span id="fb-status" class="text-sm"></span></div>
        </form>` : ''}
        ${s.token ? `<section class="card space-y-3 p-5 lg:col-span-2">
          <h2 class="eyebrow">Backup to your account</h2>
          <p class="text-sm text-gray-400">Saves your environment profiles, their assignments to games, manual game matches and custom launchers to your PenguinDB account. Systems, runner presets and the game library are already stored there. Account sign-in and playtime stay on this computer.</p>
          <div class="flex flex-wrap items-center gap-3"><button id="backup-now" class="btn btn-primary">Back up now</button><button id="backup-restore" class="btn btn-ghost">Restore from backup</button><button id="backup-delete" class="btn btn-ghost">Delete backup</button><span id="backup-info" class="text-sm text-gray-500"></span></div>
        </section>` : ''}
        <form id="runner-storage" class="card space-y-3 p-5 lg:col-span-2">
          <h2 class="eyebrow">Shared runner folder</h2>
          <label class="block space-y-1.5"><span class="text-sm text-gray-300">Absolute path</span><span class="flex gap-2"><input name="path" class="field font-mono" required disabled><button type="button" data-pick-storage class="btn btn-ghost shrink-0" disabled>Browse…</button></span></label>
          <p class="text-xs text-gray-400">Choose an empty folder. A backup and a link at the old path are retained when moving. Close games and launchers first.</p>
          <label class="block space-y-1.5"><span class="text-sm text-gray-300">When changing the folder</span><select name="move" class="field"><option value="yes">Move existing contents</option><option value="no">Do not move contents (only if current folder is empty)</option></select></label>
          <label class="flex items-start gap-2 text-sm text-gray-400"><input type="checkbox" name="flatpak" class="mt-1 accent-purple-500"> Grant existing Flatpak launcher links persistent read-only access to the new folder</label>
          <div class="flex items-center gap-3"><button type="submit" class="btn btn-primary" disabled>Change folder</button><span data-storage-status class="whitespace-pre-wrap break-words text-sm text-gray-400">Loading…</span></div>
        </form>
        <section class="card space-y-3 p-5 lg:col-span-2">
          <h2 class="eyebrow">Cache</h2>
          <p class="text-sm text-gray-400">Games, reports and runner lists from the server are kept for an hour so the app is faster and still works offline.</p>
          <div class="flex items-center gap-3"><button id="clear-cache" class="btn btn-ghost">Clear cache</button><span id="cache-info" class="text-sm text-gray-500"></span></div>
        </section>
      </div>`;
    if (draft) {
      const box = root.querySelector<HTMLElement>('#feedback');
      box?.scrollIntoView({ block: 'center' });
      box?.querySelector('textarea')?.focus();
    }
    const storage = root.querySelector<HTMLFormElement>('#runner-storage')!;
    const storageInput = storage.querySelector<HTMLInputElement>('[name=path]')!;
    const storageButton = storage.querySelector<HTMLButtonElement>('button[type=submit]')!;
    const storageBrowse = storage.querySelector<HTMLButtonElement>('[data-pick-storage]')!;
    const storageStatus = storage.querySelector<HTMLElement>('[data-storage-status]')!;
    let currentStorage = '';
    void runners.storagePath().then((path) => {
      currentStorage = path; storageInput.value = path; storageInput.disabled = false; storageButton.disabled = false; storageBrowse.disabled = false; storageStatus.textContent = '';
    }).catch((err) => { storageStatus.textContent = String(err); });
    storageBrowse.addEventListener('click', async () => {
      try {
        const path = await choosePath({ mode: 'folder', title: 'Choose shared runner folder', description: 'Choose an empty folder or create a new one.' });
        if (typeof path === 'string') storageInput.value = path;
      } catch (err) { storageStatus.textContent = String(err); }
    });
    storage.addEventListener('submit', async (event) => {
      event.preventDefault();
      const path = storageInput.value.trim();
      if (path === currentStorage) return;
      const data = new FormData(storage);
      const move = data.get('move') === 'yes';
      if (!confirm(move ? `Move shared runners to ${path}? The old folder will become a link and a backup will be kept.` : `Change the shared folder to ${path} without moving contents? This is only allowed if the current folder is empty.`)) return;
      storageButton.disabled = true;
      storageBrowse.disabled = true;
      storageInput.disabled = true;
      storageStatus.textContent = 'Changing folder… Keep the application open.';
      try {
        const result = await runners.changeStorage(path, move, data.has('flatpak'));
        currentStorage = result.path; storageInput.value = result.path;
        storageStatus.textContent = result.backup ? `Folder changed. Original backup: ${result.backup}. Keep the old path link for existing launcher links.` : 'Folder changed.';
      } catch (err) { storageStatus.textContent = String(err); }
      finally { storageButton.disabled = false; storageBrowse.disabled = false; storageInput.disabled = false; }
    });
    root.querySelector<HTMLFormElement>('#feedback')?.addEventListener('submit', async (e) => {
      e.preventDefault();
      const form = e.currentTarget as HTMLFormElement;
      const data = new FormData(form);
      const btn = form.querySelector('button')!;
      let message = String(data.get('message') ?? '').trim();
      btn.disabled = true;
      try {
        if (data.get('diag')) {
          const [v, i] = await Promise.all([getVersion().catch(() => '?'), system.info().catch(() => null)]);
          message += `\n\n--\nPenguinDB app ${v}${__BUILD__ ? ` (${__BUILD__})` : ''}` + (i ? `\n${i.distro}, kernel ${i.kernel}, ${i.desktop}/${i.displayServer}\nGPU: ${i.gpuModel} (${i.driverVersion})` : '');
          const recent = tail(5000);
          if (recent) message += `\n\n-- log\n${recent}`;
        }
        await feedback.send(data.get('type') === 'other' ? 'other' : 'bug', message);
        form.reset();
        form.querySelector('textarea')!.value = '';
        sessionStorage.removeItem(DRAFT_KEY);
        toast('Thanks, your report was sent.');
      } catch (err) {
        toast(String(err), 'err');
      } finally {
        btn.disabled = false;
      }
    });
    const info = root.querySelector<HTMLElement>('#cache-info')!;
    const showCache = () => {
      const { entries, bytes } = cache.stats();
      info.textContent = entries ? `${entries} entries · ${(bytes / 1024).toFixed(0)} KB` : 'Empty';
    };
    showCache();
    root.querySelector('#clear-cache')!.addEventListener('click', () => {
      cache.clear();
      showCache();
      toast('Cache cleared.');
    });

    const backupInfo = root.querySelector<HTMLElement>('#backup-info');
    if (backupInfo) {
      const showBackup = (at: number | null) => { backupInfo.textContent = at ? `Last backup: ${new Date(at * 1000).toLocaleString()}` : 'No backup yet'; };
      backup.get().then((b) => showBackup(b.updatedAt)).catch(() => showBackup(null));
      const guard = async (job: () => Promise<void>) => {
        try { await job(); } catch (err) { toast(String(err), 'err'); }
      };
      root.querySelector('#backup-now')!.addEventListener('click', () => void guard(async () => {
        showBackup(Math.floor(await backupNow() / 1000));
        toast('Backup saved.');
      }));
      root.querySelector('#backup-restore')!.addEventListener('click', () => void guard(async () => {
        if (!confirm('Replace profiles, assignments, matches and the games folder on this computer with the backup? Custom launchers with the same id are overwritten.')) return;
        if (await restoreBackup()) toast('Backup restored.');
        else toast('There is no backup on your account.', 'err');
      }));
      root.querySelector('#backup-delete')!.addEventListener('click', () => void guard(async () => {
        if (!confirm('Delete the backup from your account?')) return;
        await backup.remove();
        showBackup(null);
        toast('Backup deleted.');
      }));
    }

    const status = root.querySelector<HTMLElement>('#status');
    root.querySelector('#server')?.addEventListener('submit', async (e) => {
      e.preventDefault();
      const apiUrl = String(new FormData(e.target as HTMLFormElement).get('apiUrl')).trim().replace(/\/+$/, '');
      settings.save({ ...settings.get(), apiUrl });
      status!.className = 'text-sm text-gray-400';
      status!.textContent = 'Testing…';
      try {
        const r = await api.ping();
        status!.className = 'text-sm text-emerald-400';
        status!.textContent = `Connected · ${r.total} games`;
      } catch (err) {
        status!.className = 'text-sm text-red-400';
        status!.textContent = String(err);
      }
    });

    root.querySelector<HTMLFormElement>('#login')?.addEventListener('submit', async (e) => {
      e.preventDefault();
      const f = new FormData(e.target as HTMLFormElement);
      const out = root.querySelector<HTMLElement>('#login-status')!;
      out.textContent = '';
      try {
        const r = await auth.login(String(f.get('email')), String(f.get('password')), String(f.get('totp') ?? ''));
        settings.save({ ...settings.get(), token: r.token, username: r.user.name });
        toast(`Signed in as ${r.user.name}.`);
        render();
      } catch (err) {
        if (String(err) === 'two_factor_required') {
          const totp = root.querySelector('#totp')!;
          totp.classList.remove('hidden');
          totp.classList.add('block');
          root.querySelector<HTMLInputElement>('[name=totp]')!.focus();
          out.textContent = 'Enter your two-factor code.';
        } else {
          out.textContent = String(err);
        }
      }
    });

    root.querySelector('#logout')?.addEventListener('click', async () => {
      await auth.logout().catch(() => undefined);
      settings.save({ ...settings.get(), token: '', username: '' });
      render();
    });

    if (s.token) {
      auth.me().then((me) => {
        const n = Object.values(me.libraryCounts ?? {}).reduce((a, b) => a + b, 0);
        const el = root.querySelector('#counts');
        if (el) el.textContent = `${n} games in your library`;
        const av = root.querySelector('#avatar');
        if (av && me.avatar) av.innerHTML = avatarHtml(me.avatar, s.username);
      }).catch(() => {
        settings.save({ ...settings.get(), token: '', username: '' });
        toast('Session expired, please sign in again.', 'err');
        render();
      });
    }
  };
  render();
};
