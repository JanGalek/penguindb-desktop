import { choosePath } from '../folderPicker';
import { custom, CustomGame, CustomLauncher } from '../api';
import { esc, makeDraggable, toast } from '../ui';

const slug = (text: string): string => text.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '').slice(0, 40) || 'item';
const uid = (text: string, taken: string[]): string => {
  let id = slug(text);
  while (taken.includes(id)) id = `${slug(text)}-${Math.random().toString(36).slice(2, 6)}`;
  return id;
};

const shellWord = (path: string): string => (/^[\w./:@%+=,-]+$/.test(path) ? path : `'${path.replace(/'/g, `'\\''`)}'`);

const openDialog = (heading: string, body: string, submit: (form: HTMLFormElement) => Promise<void> | void): Promise<boolean> =>
  new Promise((resolve) => {
    const dialog = document.createElement('dialog');
    dialog.className = 'report-dialog';
    dialog.innerHTML = `
      <form class="space-y-4 p-6">
        <header data-drag class="flex cursor-move items-center justify-between gap-4"><h2 class="page-title !text-xl">${esc(heading)}</h2>
          <button type="button" class="wbtn" data-close aria-label="Close">✕</button></header>
        ${body}
        <p data-error class="hidden text-sm text-red-400"></p>
        <div class="flex justify-end gap-2"><button type="button" class="btn btn-ghost" data-close>Cancel</button><button class="btn btn-primary">Save</button></div>
      </form>`;
    document.body.append(dialog);
    makeDraggable(dialog);
    const finish = (ok: boolean) => {
      dialog.close();
      dialog.remove();
      resolve(ok);
    };
    dialog.addEventListener('click', (e) => {
      if ((e.target as HTMLElement).closest('[data-close]')) finish(false);
    });
    dialog.addEventListener('cancel', (e) => {
      e.preventDefault();
      finish(false);
    });
    const form = dialog.querySelector('form')!;
    form.addEventListener('click', async (e) => {
      const btn = (e.target as HTMLElement).closest<HTMLElement>('[data-pick]');
      if (!btn) return;
      const field = btn.parentElement!.querySelector<HTMLInputElement>('input')!;
      try {
        const picked = await choosePath({
          mode: btn.dataset.pick === 'dir' ? 'folder' : 'file',
          title: field.name === 'command' ? 'Choose program' : field.name === 'cover' ? 'Choose cover image' : 'Choose working directory',
          initialPath: field.name !== 'command' && /^(\/|~(?:\/|$))/.test(field.value.trim()) ? field.value.trim() : undefined,
        });
        if (typeof picked !== 'string') return;
        field.value = field.name === 'command' && /\.exe$/i.test(picked) ? `wine ${shellWord(picked)}` : field.name === 'command' ? shellWord(picked) : picked;
        field.dispatchEvent(new Event('input', { bubbles: true }));
      } catch (err) {
        toast(String(err), 'err');
      }
    });
    form.addEventListener('submit', async (e) => {
      e.preventDefault();
      try {
        await submit(form);
        finish(true);
      } catch (err) {
        const box = dialog.querySelector<HTMLElement>('[data-error]')!;
        box.textContent = String(err);
        box.classList.remove('hidden');
      }
    });
    dialog.showModal();
    dialog.querySelector<HTMLInputElement>('input')?.focus();
  });

const input = (name: string, label: string, value = '', placeholder = '', hint = '', pick?: 'file' | 'dir'): string =>
  `<label class="block text-xs text-gray-400">${label}<span class="mt-1 flex gap-2"><input name="${name}" class="field w-full" value="${esc(value)}" placeholder="${esc(placeholder)}" spellcheck="false" autocomplete="off">${pick ? `<button type="button" class="btn btn-ghost btn-sm shrink-0" data-pick="${pick}">Browse…</button>` : ''}</span>${hint ? `<span class="mt-1 block text-[11px] text-gray-500">${hint}</span>` : ''}</label>`;

const value = (form: HTMLFormElement, name: string): string => (form.elements.namedItem(name) as HTMLInputElement).value.trim();

/** Creates a launcher, or renames an existing one. Resolves to the launcher id when saved. */
export const editLauncher = async (existing?: CustomLauncher): Promise<string | null> => {
  let saved: string | null = null;
  const all = await custom.list();
  const ok = await openDialog(existing ? 'Rename launcher' : 'Add a custom launcher', input('name', 'Name', existing?.name ?? '', 'Epic Games Store, itch.io, my emulators…', 'A launcher is a list of games you start with your own command.'), async (form) => {
    const name = value(form, 'name');
    if (!name) throw new Error('Enter a name.');
    const launcher = existing ? { ...existing, name } : { id: uid(name, all.map((l) => l.id)), name, games: [] };
    await custom.save(launcher);
    saved = launcher.id;
  });
  return ok ? saved : null;
};

/** Adds or edits a game of a custom launcher. */
export const editGame = async (launcher: CustomLauncher, game?: CustomGame): Promise<string | null> => {
  let saved: string | null = null;
  const body = [
    input('title', 'Title', game?.title ?? '', 'Hades'),
    input('command', 'Command', game?.command ?? '', 'wine ~/Games/Hades/Hades.exe', 'Runs through the shell, so wrappers, Wine, Proton scripts and paths with ~ all work. Browse picks a program; .exe files get a wine prefix.', 'file'),
    input('cwd', 'Working directory (optional)', game?.cwd ?? '', '~/Games/Hades', '', 'dir'),
    input('cover', 'Cover image (optional)', game?.cover ?? '', '/home/me/Pictures/hades.png or https://…', '', 'file'),
  ].join('');
  const ok = await openDialog(game ? `Edit ${game.title}` : 'Add a game', body, async (form) => {
    const title = value(form, 'title');
    const command = value(form, 'command');
    if (!title || !command) throw new Error('A title and a command are required.');
    const next: CustomGame = { env: [], wrappers: [], args: '', ...game, id: game?.id ?? uid(title, launcher.games.map((g) => g.id)), title, command, cwd: value(form, 'cwd'), cover: value(form, 'cover') };
    const games = game ? launcher.games.map((g) => (g.id === game.id ? next : g)) : [...launcher.games, next];
    await custom.save({ ...launcher, games });
    saved = next.id;
  });
  return ok ? saved : null;
};

export const removeGame = async (launcher: CustomLauncher, game: CustomGame): Promise<boolean> => {
  if (!confirm(`Remove ${game.title} from ${launcher.name}? The game files are not touched.`)) return false;
  try {
    await custom.save({ ...launcher, games: launcher.games.filter((g) => g.id !== game.id) });
    return true;
  } catch (err) {
    toast(String(err), 'err');
    return false;
  }
};

export const removeLauncher = async (launcher: CustomLauncher): Promise<boolean> => {
  if (!confirm(`Remove the launcher ${launcher.name} and its ${launcher.games.length} games from PenguinDB? The games themselves are not touched.`)) return false;
  try {
    await custom.remove(launcher.id);
    return true;
  } catch (err) {
    toast(String(err), 'err');
    return false;
  }
};
