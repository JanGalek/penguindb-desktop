import { system } from '../api';
import { Hardware, Profile, TOGGLES, Toggle, effectiveEnv, envLines, steamLaunchOptions, toggleGroups, validate, wrapperCommand } from '../env';
import { profiles } from '../profiles';
import { esc, pageHeader } from '../ui';
import type { View } from './types';

const hints = (t: Toggle): string => {
  const parts = [t.gpu && `${t.gpu.join('/')} GPU`, t.session && `${t.session === 'wayland' ? 'Wayland' : 'X11'} session`, t.kernel && `kernel ${t.kernel.join('.')}+`, t.requires && `needs ${t.requires.map((r) => TOGGLES.find((x) => x.id === r)?.label ?? r).join(' or ')}`].filter(Boolean);
  return parts.length ? `<span class="mt-0.5 block text-[11px] text-purple-300/80">${parts.join(' · ')}</span>` : '';
};

const outputs = (p: Profile): { id: string; label: string; hint: string; text: string }[] => [
  { id: 'steam', label: 'Steam launch options', hint: 'Paste into the game’s Properties → Launch options.', text: steamLaunchOptions(p) },
  { id: 'env', label: 'Environment variables', hint: 'One per line, for Lutris, Heroic and Bottles.', text: envLines(p) },
  { id: 'wrapper', label: 'Command prefix', hint: 'For launchers with a separate wrapper field.', text: wrapperCommand(p) },
];

export const environmentView: View = (root) => {
  const list = profiles.load();
  if (!list.length) profiles.create(list, 'Default');
  const wanted = localStorage.getItem('penguindb.profile.selected');
  localStorage.removeItem('penguindb.profile.selected');
  let currentId = list.find((p) => p.id === wanted)?.id ?? list[0].id;
  const current = (): Profile => list.find((p) => p.id === currentId) ?? list[0];
  const persist = () => profiles.save(list);
  let hw: Hardware | undefined;
  system.info().then((i) => { hw = { gpuVendor: i.gpuVendor, kernel: i.kernel, displayServer: i.displayServer }; renderResults(); }).catch(() => undefined);

  const renderResults = () => {
    const p = current();
    const issues = validate(p, hw);
    root.querySelector('#issues')!.innerHTML = issues
      .map((i) => `<li class="${i.level === 'error' ? 'text-red-400' : 'text-amber-300'}">${i.level === 'error' ? '✕' : '!'} ${esc(i.text)}</li>`)
      .join('');
    root.querySelector('#outputs')!.innerHTML = outputs(p)
      .map((o) => `
        <div class="mb-3">
          <div class="mb-1 flex items-center justify-between gap-2"><div><p class="text-sm font-medium text-gray-200">${o.label}</p><p class="text-xs text-gray-500">${o.hint}</p></div>
            <button class="btn btn-ghost !px-3 !py-1 text-xs" data-copy="${o.id}" ${o.text ? '' : 'disabled'}>Copy</button></div>
          <pre class="overflow-x-auto whitespace-pre-wrap break-all rounded-lg bg-dark-800 p-3 font-mono text-xs text-gray-300">${esc(o.text) || '<span class="text-gray-600">(empty)</span>'}</pre>
        </div>`)
      .join('');
    root.querySelector('#count')!.textContent = `${effectiveEnv(p).length} variables`;
  };

  const varRow = (v: Profile['vars'][number], i: number) => `
    <div class="grid grid-cols-[auto_2fr_3fr_auto] items-center gap-2" data-var="${i}">
      <input type="checkbox" data-field="enabled" ${v.enabled ? 'checked' : ''} class="h-4 w-4 accent-purple-500" title="Enabled">
      <input data-field="key" value="${esc(v.key)}" placeholder="NAME" class="field min-w-0 font-mono text-xs" spellcheck="false">
      <input data-field="value" value="${esc(v.value)}" placeholder="value" class="field min-w-0 font-mono text-xs" spellcheck="false">
      <button class="btn btn-ghost !px-2 !py-1 text-xs" data-del-var="${i}" title="Remove">✕</button>
    </div>`;

  const renderEditor = () => {
    const p = current();
    root.querySelector('#editor')!.innerHTML = `
      <div class="mb-4 flex items-center gap-2">
        <input id="name" value="${esc(p.name)}" class="field flex-1 text-base font-semibold" maxlength="60">
        <button class="btn btn-ghost text-xs" data-duplicate>Duplicate</button>
        <button class="btn btn-ghost text-xs" data-delete ${list.length < 2 ? 'disabled' : ''}>Delete</button>
      </div>
      <section class="card mb-4 p-4">
        <h2 class="mb-3 font-semibold text-white">Options</h2>
        ${toggleGroups().map((g) => `
          <p class="mb-1 mt-3 text-xs font-semibold uppercase tracking-wider text-gray-500 first:mt-0">${g.group}</p>
          <div class="grid gap-1 sm:grid-cols-2">${g.toggles.map((t) => `
            <label class="flex cursor-pointer items-start gap-2 rounded-lg p-2 hover:bg-dark-700/60">
              <input type="checkbox" data-toggle="${t.id}" ${p.toggles.includes(t.id) ? 'checked' : ''} class="mt-0.5 h-4 w-4 accent-purple-500">
              <span><span class="block text-sm text-gray-200">${t.label}</span><span class="block text-xs text-gray-500">${t.description}</span>${hints(t)}</span>
            </label>`).join('')}</div>`).join('')}
      </section>
      <section class="card mb-4 p-4">
        <div class="mb-3 flex items-center justify-between"><h2 class="font-semibold text-white">Custom variables</h2><button class="btn btn-ghost !px-3 !py-1 text-xs" data-add-var>Add variable</button></div>
        <div id="vars" class="space-y-2">${p.vars.map(varRow).join('') || '<p class="text-xs text-gray-500">No custom variables.</p>'}</div>
        <label class="mt-4 block text-xs text-gray-400">Extra game arguments<input id="args" value="${esc(p.args)}" placeholder="-windowed -novid" class="field mt-1 w-full font-mono text-xs" spellcheck="false"></label>
      </section>
      <section class="card p-4">
        <div class="mb-3 flex items-center justify-between"><h2 class="font-semibold text-white">Result</h2><span id="count" class="text-xs text-gray-500"></span></div>
        <ul id="issues" class="mb-3 space-y-1 text-xs"></ul>
        <div id="outputs"></div>
      </section>`;
    renderResults();
  };

  const renderList = () => {
    root.querySelector('#profiles')!.innerHTML = list
      .map((p) => `<button data-select="${p.id}" class="block w-full truncate rounded-lg px-3 py-2 text-left text-sm ${p.id === currentId ? 'bg-purple-600/20 text-purple-200' : 'text-gray-300 hover:bg-dark-700/60'}">${esc(p.name || 'Untitled')}</button>`)
      .join('');
  };

  root.innerHTML = `
    ${pageHeader('Environment', 'Reusable profiles of environment variables and optimisations. Pick options, then copy the result into your launcher.', '<a class="btn btn-ghost" href="#/performance">Install gaming tools</a>')}
    <div class="grid gap-6 lg:grid-cols-[14rem_1fr]">
      <aside><div id="profiles" class="space-y-1"></div><button class="btn btn-primary mt-3 w-full text-sm" data-new>New profile</button></aside>
      <div id="editor"></div>
    </div>`;

  root.addEventListener('click', async (e) => {
    const el = e.target as HTMLElement;
    const p = current();
    const closest = (sel: string) => el.closest<HTMLElement>(sel);
    if (closest('[data-select]')) {
      currentId = closest('[data-select]')!.dataset.select!;
    } else if (closest('[data-new]')) {
      currentId = profiles.create(list, 'New profile').id;
    } else if (closest('[data-duplicate]')) {
      const copy = profiles.create(list, `${p.name} copy`);
      Object.assign(copy, { toggles: [...p.toggles], vars: p.vars.map((v) => ({ ...v })), args: p.args });
      persist();
      currentId = copy.id;
    } else if (closest('[data-delete]') && list.length > 1 && confirm(`Delete profile “${p.name}”?`)) {
      list.splice(list.indexOf(p), 1);
      currentId = list[0].id;
      persist();
    } else if (closest('[data-add-var]')) {
      p.vars.push({ key: '', value: '', enabled: true });
      persist();
    } else if (closest('[data-del-var]')) {
      p.vars.splice(Number(closest('[data-del-var]')!.dataset.delVar), 1);
      persist();
    } else if (closest('[data-copy]')) {
      const out = outputs(p).find((o) => o.id === closest('[data-copy]')!.dataset.copy)!;
      const btn = closest('[data-copy]')!;
      try {
        await navigator.clipboard.writeText(out.text);
        btn.textContent = 'Copied';
      } catch {
        btn.textContent = 'Copy failed';
      }
      setTimeout(() => (btn.textContent = 'Copy'), 1500);
      return;
    } else {
      return;
    }
    renderList();
    renderEditor();
  });

  root.addEventListener('input', (e) => {
    const el = e.target as HTMLInputElement;
    const p = current();
    const row = el.closest<HTMLElement>('[data-var]');
    if (row) {
      const v = p.vars[Number(row.dataset.var)];
      const field = el.dataset.field as 'key' | 'value' | 'enabled';
      if (field === 'enabled') v.enabled = el.checked;
      else v[field] = el.value;
    } else if (el.dataset.toggle) {
      p.toggles = el.checked ? [...p.toggles, el.dataset.toggle] : p.toggles.filter((t) => t !== el.dataset.toggle);
    } else if (el.id === 'name') {
      p.name = el.value;
      renderList();
    } else if (el.id === 'args') {
      p.args = el.value;
    } else {
      return;
    }
    persist();
    renderResults();
  });

  renderList();
  renderEditor();
};
