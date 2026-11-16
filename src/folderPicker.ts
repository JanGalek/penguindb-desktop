import { FolderListing, runners } from './api';
import { esc } from './ui';

const folderIcon = '<svg class="h-5 w-5 shrink-0 text-violet-300" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" aria-hidden="true"><path d="M3 6a2 2 0 0 1 2-2h5l2 2h7a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/></svg>';
const fileIcon = '<svg class="h-5 w-5 shrink-0 text-gray-400" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" aria-hidden="true"><path d="M6 3h8l4 4v14H6zM14 3v5h4"/></svg>';

interface PickerOptions {
  mode: 'folder' | 'file';
  title: string;
  description?: string;
  initialPath?: string;
  extensions?: string[];
}

export function choosePath(options: PickerOptions): Promise<string | null> {
  return new Promise((resolve) => {
    const dialog = document.createElement('dialog');
    dialog.className = 'report-dialog';
    dialog.setAttribute('aria-labelledby', 'folder-picker-title');
    dialog.innerHTML = `<div class="space-y-4 p-6">
      <div class="flex items-start gap-3"><span class="rounded-xl bg-violet-500/15 p-2">${folderIcon}</span><div><h2 id="folder-picker-title" class="page-title !text-xl">${esc(options.title)}</h2>${options.description ? `<p class="mt-1 text-sm text-gray-400">${esc(options.description)}</p>` : ''}</div></div>
      <form data-location class="flex gap-2"><label class="sr-only" for="folder-path">Folder path</label><input id="folder-path" class="field min-w-0 flex-1 font-mono text-sm" placeholder="/home/…" spellcheck="false"><button class="btn btn-ghost shrink-0" type="submit">Go</button></form>
      <div class="flex flex-wrap items-center gap-2"><button type="button" class="btn btn-ghost btn-sm" data-home>Home</button><button type="button" class="btn btn-ghost btn-sm" data-up>Up</button><label class="ml-auto flex items-center gap-2 text-xs text-gray-400"><input type="checkbox" data-hidden class="accent-purple-500"> Show hidden items</label>${options.extensions?.length ? '<label class="flex items-center gap-2 text-xs text-gray-400"><input type="checkbox" data-all-files class="accent-purple-500"> Show all files</label>' : ''}</div>
      <div data-folders class="h-64 overflow-y-auto rounded-xl border border-white/10 bg-black/20" aria-label="Files and folders"></div>
      <p data-message role="status" class="whitespace-pre-wrap break-words text-xs text-amber-300"></p>
      <form data-create class="flex gap-2"><label class="sr-only" for="new-folder-name">New folder name</label><input id="new-folder-name" class="field min-w-0 flex-1 text-sm" placeholder="New folder name" spellcheck="false"><button class="btn btn-ghost shrink-0" type="submit">Create folder</button></form>
      <div class="flex flex-wrap justify-end gap-2"><button type="button" class="btn btn-ghost" data-cancel>Cancel</button><button type="button" class="btn btn-primary" data-select disabled>${options.mode === 'file' ? 'Select file' : 'Select this folder'}</button></div>
    </div>`;
    const q = <T extends HTMLElement>(selector: string) => dialog.querySelector<T>(selector)!;
    const pathInput = q<HTMLInputElement>('#folder-path');
    const folders = q<HTMLElement>('[data-folders]');
    const message = q<HTMLElement>('[data-message]');
    const hidden = q<HTMLInputElement>('[data-hidden]');
    const select = q<HTMLButtonElement>('[data-select]');
    const up = q<HTMLButtonElement>('[data-up]');
    let listing: FolderListing | null = null;
    let selectedFile: string | null = null;
    let busy = false;
    let creating = false;
    let closed = false;

    const done = (path: string | null) => {
      if (creating || closed) return;
      closed = true;
      dialog.close();
      dialog.remove();
      resolve(path);
    };
    const setBusy = (value: boolean) => {
      busy = value;
      dialog.querySelectorAll<HTMLButtonElement>('[data-home], [data-up], [data-location] button, [data-create] button, [data-dir], [data-file]').forEach((button) => { button.disabled = value; });
      select.disabled = value || !listing || (options.mode === 'file' && !selectedFile);
      up.disabled = value || !listing?.parent;
      q<HTMLButtonElement>('[data-cancel]').disabled = creating;
    };
    const renderFolders = () => {
      if (!listing) { folders.innerHTML = ''; return; }
      const visible = listing.folders.map((name, index) => ({ name, index })).filter(({ name }) => hidden.checked || !name.startsWith('.'));
      const allFiles = dialog.querySelector<HTMLInputElement>('[data-all-files]')?.checked;
      const files = options.mode === 'file' ? listing.files.map((name, index) => ({ name, index })).filter(({ name }) => (hidden.checked || !name.startsWith('.')) && (allFiles || !options.extensions?.length || options.extensions.some((ext) => name.toLowerCase().endsWith(`.${ext.toLowerCase()}`)))) : [];
      if (selectedFile && !files.some(({ name }) => name === selectedFile)) selectedFile = null;
      folders.innerHTML = [...visible.map(({ name, index }) => `<button type="button" data-dir="${index}" class="flex w-full items-center gap-3 border-b border-white/5 px-4 py-2.5 text-left text-sm text-gray-200 last:border-0 hover:bg-white/5 focus-visible:bg-white/10">${folderIcon}<span class="min-w-0 flex-1 truncate">${esc(name)}</span><span class="text-gray-500" aria-hidden="true">›</span></button>`),
        ...files.map(({ name, index }) => `<button type="button" data-file="${index}" aria-pressed="${name === selectedFile}" class="flex w-full items-center gap-3 border-b border-white/5 px-4 py-2.5 text-left text-sm text-gray-200 last:border-0 hover:bg-white/5 focus-visible:bg-white/10 ${name === selectedFile ? 'bg-violet-500/20' : ''}">${fileIcon}<span class="min-w-0 flex-1 truncate">${esc(name)}</span></button>`)].join('') || '<p class="p-5 text-sm text-gray-500">No items to show.</p>';
      select.disabled = busy || (options.mode === 'file' && !selectedFile);
    };
    const navigate = async (path?: string) => {
      if (busy) return;
      setBusy(true);
      message.textContent = 'Loading folders…';
      try {
        const next = await runners.browseFolders(path, options.mode === 'file');
        if (closed) return;
        listing = next;
        selectedFile = null;
        pathInput.value = next.path;
        renderFolders();
        message.textContent = next.warnings.join('\n');
      } catch (err) {
        if (closed) return;
        if (listing) {
          pathInput.value = listing.path;
          message.textContent = String(err);
        } else if (path) {
          try {
            const home = await runners.browseFolders(undefined, options.mode === 'file');
            if (closed) return;
            listing = home;
            pathInput.value = home.path;
            renderFolders();
            message.textContent = `${String(err)}\nShowing Home instead.${home.warnings.length ? `\n${home.warnings.join('\n')}` : ''}`;
          } catch (homeError) {
            message.textContent = `${String(err)}\nCannot open Home: ${String(homeError)}`;
          }
        } else {
          message.textContent = String(err);
        }
      } finally { if (!closed) setBusy(false); }
    };
    q<HTMLFormElement>('[data-location]').addEventListener('submit', (event) => {
      event.preventDefault();
      void navigate(pathInput.value.trim());
    });
    q<HTMLFormElement>('[data-create]').addEventListener('submit', async (event) => {
      event.preventDefault();
      if (busy || !listing) return;
      const input = q<HTMLInputElement>('#new-folder-name');
      if (!input.value) { message.textContent = 'Enter a folder name.'; return; }
      creating = true;
      setBusy(true);
      message.textContent = 'Creating folder…';
      try {
        const path = await runners.createFolder(listing.path, input.value);
        input.value = '';
        creating = false;
        setBusy(false);
        await navigate(path);
      } catch (err) {
        message.textContent = String(err);
      } finally { creating = false; if (!closed) setBusy(false); }
    });
    hidden.addEventListener('change', renderFolders);
    dialog.querySelector<HTMLInputElement>('[data-all-files]')?.addEventListener('change', renderFolders);
    dialog.addEventListener('click', (event) => {
      const target = event.target as HTMLElement;
      if (target.closest('[data-cancel]')) done(null);
      else if (target.closest('[data-select]') && !busy && listing) {
        if (options.mode === 'folder') done(listing.path);
        else if (selectedFile) done(`${listing.path === '/' ? '' : listing.path}/${selectedFile}`);
      }
      else if (target.closest('[data-home]')) void navigate();
      else if (target.closest('[data-up]') && listing?.parent) void navigate(listing.parent);
      else {
        const index = target.closest<HTMLElement>('[data-dir]')?.dataset.dir;
        if (index !== undefined && listing) {
          const name = listing.folders[Number(index)];
          if (name !== undefined) void navigate(`${listing.path === '/' ? '' : listing.path}/${name}`);
        } else {
          const fileIndex = target.closest<HTMLElement>('[data-file]')?.dataset.file;
          if (fileIndex !== undefined && listing) {
            selectedFile = listing.files[Number(fileIndex)] ?? null;
            dialog.querySelectorAll<HTMLButtonElement>('[data-file]').forEach((button) => {
              const selected = listing?.files[Number(button.dataset.file)] === selectedFile;
              button.setAttribute('aria-pressed', String(selected));
              button.classList.toggle('bg-violet-500/20', selected);
            });
            select.disabled = busy || !selectedFile;
          }
        }
      }
    });
    dialog.addEventListener('cancel', (event) => { event.preventDefault(); done(null); });
    document.body.append(dialog);
    dialog.showModal();
    void navigate(options.initialPath);
  });
}
