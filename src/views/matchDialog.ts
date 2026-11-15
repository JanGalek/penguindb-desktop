import { api, GameSummary } from '../api';
import { esc, makeDraggable, ratingBadge } from '../ui';

/** Lets the user search the catalogue and pick the game a library entry belongs to. */
export const pickGame = (initial: string, heading = 'Match with PenguinDB'): Promise<GameSummary | null> =>
  new Promise((resolve) => {
    const dialog = document.createElement('dialog');
    dialog.className = 'report-dialog';
    dialog.innerHTML = `
      <div class="space-y-4 p-6">
        <header data-drag class="flex cursor-move items-center justify-between gap-4"><h2 class="page-title !text-xl">${esc(heading)}</h2>
          <button type="button" class="wbtn" data-close aria-label="Close">✕</button></header>
        <input class="field" data-q placeholder="Search the catalogue…" value="${esc(initial)}">
        <ul data-results class="max-h-80 space-y-1 overflow-y-auto"></ul>
      </div>`;
    document.body.append(dialog);
    makeDraggable(dialog);
    const list = dialog.querySelector<HTMLElement>('[data-results]')!;
    const input = dialog.querySelector<HTMLInputElement>('[data-q]')!;
    let results: GameSummary[] = [];
    let timer = 0;
    const search = async () => {
      list.innerHTML = '<li class="text-sm text-gray-500">Searching…</li>';
      try {
        results = input.value.trim() ? (await api.searchGames(input.value.trim(), 1, 12)).games : [];
        list.innerHTML = results.length
          ? results.map((g, i) => `<li><button type="button" data-i="${i}" class="flex w-full items-center justify-between gap-3 rounded-lg px-3 py-2 text-left text-sm hover:bg-white/5"><span class="truncate">${esc(g.title)}</span>${ratingBadge(g.rating)}</button></li>`).join('')
          : '<li class="text-sm text-gray-500">Nothing found.</li>';
      } catch (err) {
        list.innerHTML = `<li class="text-sm text-red-400">${esc(String(err))}</li>`;
      }
    };
    const done = (g: GameSummary | null) => {
      dialog.close();
      dialog.remove();
      resolve(g);
    };
    input.addEventListener('input', () => {
      clearTimeout(timer);
      timer = window.setTimeout(search, 300);
    });
    dialog.addEventListener('click', (e) => {
      const t = e.target as HTMLElement;
      const i = t.closest<HTMLElement>('[data-i]')?.dataset.i;
      if (i !== undefined) done(results[Number(i)]);
      else if (t.closest('[data-close]') || t === dialog) done(null);
    });
    dialog.addEventListener('cancel', () => done(null));
    dialog.showModal();
    void search();
  });
