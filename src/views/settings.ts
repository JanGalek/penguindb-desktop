import { cache } from '../cache';
import { api, auth, feedback, system } from '../api';
import { getVersion } from '@tauri-apps/api/app';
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
