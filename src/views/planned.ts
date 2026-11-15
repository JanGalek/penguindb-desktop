import { esc } from '../ui';
import type { View } from './types';

export const planned = (title: string, text: string, items: string[]): View => (root) => {
  root.innerHTML = `
    <h1 class="mb-1 text-2xl font-bold text-white">${esc(title)}</h1>
    <p class="mb-6 text-sm text-gray-400">${esc(text)}</p>
    <div class="card p-5"><p class="mb-3 text-xs font-semibold uppercase tracking-wider text-purple-300">Planned</p>
      <ul class="list-disc space-y-1.5 pl-5 text-sm text-gray-300">${items.map((i) => `<li>${esc(i)}</li>`).join('')}</ul></div>`;
};
