import { api } from '../api';
import { settings } from '../settings';
import { esc } from '../ui';
import type { View } from './types';

export const settingsView: View = (root) => {
  const s = settings.get();
  root.innerHTML = `
    <h1 class="mb-6 text-2xl font-bold text-white">Settings</h1>
    <form id="f" class="card max-w-xl space-y-4 p-5">
      <label class="block space-y-1.5"><span class="text-sm font-medium text-gray-300">PenguinDB server</span>
        <input name="apiUrl" class="field font-mono" value="${esc(s.apiUrl)}"></label>
      <div class="flex items-center gap-3"><button class="btn btn-primary">Save and test</button><span id="status" class="text-sm"></span></div>
    </form>`;
  const status = root.querySelector<HTMLElement>('#status')!;
  root.querySelector('form')!.addEventListener('submit', async (e) => {
    e.preventDefault();
    const apiUrl = String(new FormData(e.target as HTMLFormElement).get('apiUrl')).trim().replace(/\/+$/, '');
    settings.save({ apiUrl });
    status.className = 'text-sm text-gray-400';
    status.textContent = 'Testing…';
    try {
      const r = await api.searchGames('', 1, 1);
      status.className = 'text-sm text-emerald-400';
      status.textContent = `Connected · ${r.total} games`;
    } catch (err) {
      status.className = 'text-sm text-red-400';
      status.textContent = String(err);
    }
  });
};
