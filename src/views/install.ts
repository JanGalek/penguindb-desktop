import { choosePath } from '../folderPicker';
import { custom, installer, InstallPlan, runners } from '../api';
import { launcherSetup, shellQuote, effectiveEnv } from '../env';
import { assignments, profiles } from '../profiles';
import { esc, pageHeader, toast } from '../ui';
import type { View } from './types';

const ROOT_KEY = 'penguindb.gamesRoot';
const LAUNCHER_ID = 'installed';
const WINDOWS_FILES = ['exe', 'msi', 'bat', 'lnk'];

const slug = (text: string): string => text.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '').slice(0, 40) || 'game';
const folderName = (text: string): string => text.replace(/[\\/:*?"<>|]+/g, ' ').replace(/\s+/g, ' ').trim() || 'Game';
const titleOf = (file: string): string => (file.split('/').pop() ?? '').replace(/\.(exe|msi)$/i, '').replace(/[_-]?(setup|installer|install)[_-]?/gi, ' ').replace(/[_]+/g, ' ').trim();

export const installView: View = async (root) => {
  const dirs = (await runners.list().catch(() => [])) ?? [];
  const builds = dirs.filter((d) => d.kind === 'wine' || d.kind === 'proton').flatMap((d) => d.runners.map((r) => ({ name: r.name, path: r.path, proton: d.kind === 'proton', where: d.launcher })));
  const list = profiles.load();
  const gamesRoot = localStorage.getItem(ROOT_KEY) ?? '~/Games';
  let plan: InstallPlan | null = null;
  let installedTitle = '';
  let profileId = '';

  root.innerHTML = `${pageHeader('Install a game', 'Run a Windows installer in its own Wine or Proton prefix, inside a folder you choose, then add the game to your launchers.')}
    <section class="card mb-4 space-y-4 p-5">
      <label class="block text-xs text-gray-400">Installer
        <span class="mt-1 flex gap-2"><input id="file" class="field w-full" placeholder="~/Downloads/setup.exe" spellcheck="false"><button class="btn btn-ghost btn-sm shrink-0" data-pick-file>Browse…</button></span></label>
      <div class="grid gap-4 sm:grid-cols-2">
        <label class="block text-xs text-gray-400">Game name<input id="title" class="field mt-1 w-full" placeholder="Hades"></label>
        <label class="block text-xs text-gray-400">Games folder
          <span class="mt-1 flex gap-2"><input id="root" class="field w-full" value="${esc(gamesRoot)}" spellcheck="false"><button class="btn btn-ghost btn-sm shrink-0" data-pick-root>Browse…</button></span></label>
        <label class="block text-xs text-gray-400">Runner
          <select id="runner" class="field mt-1 w-full"><option value="">System Wine (wine)</option>${builds.map((b, i) => `<option value="${i}">${esc(b.name)} · ${esc(b.where)}</option>`).join('')}</select></label>
        <label class="block text-xs text-gray-400">Environment profile
          <select id="profile" class="field mt-1 w-full"><option value="">None</option>${list.map((p) => `<option value="${esc(p.id)}">${esc(p.name)}</option>`).join('')}</select></label>
      </div>
      <p id="where" class="font-mono text-xs text-gray-500"></p>
      <div class="flex items-center gap-3"><button class="btn btn-primary" id="run">Run installer</button><span id="status" class="text-sm text-gray-400"></span></div>
    </section>
    <section id="after" class="card hidden space-y-3 p-5">
      <h2 class="font-semibold text-white">Add the installed game</h2>
      <p class="text-xs text-gray-500">Pick the game’s program, usually in the prefix under <code>drive_c/Program Files</code> or the folder you chose in the installer.</p>
      <label class="block text-xs text-gray-400">Game program
        <span class="mt-1 flex gap-2"><input id="exe" class="field w-full" spellcheck="false"><button class="btn btn-ghost btn-sm shrink-0" data-pick-exe>Browse…</button></span></label>
      <button class="btn btn-primary" id="add">Add to launchers</button>
    </section>`;

  const q = <T extends HTMLElement>(sel: string) => root.querySelector<T>(sel)!;
  const folder = () => `${q<HTMLInputElement>('#root').value.trim().replace(/\/$/, '')}/${folderName(q<HTMLInputElement>('#title').value)}`;
  const showWhere = () => (q('#where').textContent = `Installs into ${folder()}`);
  q('#title').addEventListener('input', showWhere);
  q('#root').addEventListener('input', showWhere);
  showWhere();

  const pick = async (target: string, options: Parameters<typeof choosePath>[0]) => {
    try {
      const picked = await choosePath(options);
      if (typeof picked === 'string') {
        q<HTMLInputElement>(target).value = picked;
        q(target).dispatchEvent(new Event('input', { bubbles: true }));
      }
    } catch (err) {
      toast(String(err), 'err');
    }
  };

  root.addEventListener('click', async (e) => {
    const el = e.target as HTMLElement;
    if (el.closest('[data-pick-file]')) {
      await pick('#file', { mode: 'file', title: 'Choose installer', extensions: WINDOWS_FILES });
      if (!q<HTMLInputElement>('#title').value) {
        q<HTMLInputElement>('#title').value = titleOf(q<HTMLInputElement>('#file').value);
        showWhere();
      }
    } else if (el.closest('[data-pick-root]')) {
      await pick('#root', { mode: 'folder', title: 'Choose games folder', initialPath: q<HTMLInputElement>('#root').value.trim() || undefined });
    } else if (el.closest('[data-pick-exe]')) {
      await pick('#exe', { mode: 'file', title: 'Choose game program', initialPath: plan?.driveC, extensions: WINDOWS_FILES });
    } else if (el.closest('#run')) {
      const btn = el.closest<HTMLButtonElement>('#run')!;
      const file = q<HTMLInputElement>('#file').value.trim();
      const title = q<HTMLInputElement>('#title').value.trim();
      if (!file || !title) return toast('Choose an installer and enter a game name.', 'err');
      const build = builds[Number(q<HTMLSelectElement>('#runner').value)];
      profileId = q<HTMLSelectElement>('#profile').value;
      const profile = list.find((p) => p.id === profileId);
      localStorage.setItem(ROOT_KEY, q<HTMLInputElement>('#root').value.trim());
      btn.disabled = true;
      q('#status').textContent = 'The installer is running. Finish it, then come back here.';
      try {
        const outcome = await installer.run({ installer: file, runnerDir: build?.path ?? '', proton: !!build?.proton, folder: folder(), env: profile ? effectiveEnv(profile) : [] });
        plan = outcome.plan;
        installedTitle = title;
        q('#status').textContent = outcome.exitCode === 0 || outcome.exitCode === null ? 'The installer finished.' : `The installer exited with code ${outcome.exitCode}.`;
        q('#after').classList.remove('hidden');
      } catch (err) {
        q('#status').textContent = '';
        toast(String(err), 'err', 8000);
      } finally {
        btn.disabled = false;
      }
    } else if (el.closest('#add') && plan) {
      const exe = q<HTMLInputElement>('#exe').value.trim();
      if (!exe) return toast('Pick the game’s program.', 'err');
      try {
        const all = await custom.list();
        const launcher = all.find((l) => l.id === LAUNCHER_ID) ?? { id: LAUNCHER_ID, name: 'Installed with PenguinDB', games: [] };
        let id = slug(installedTitle);
        while (launcher.games.some((g) => g.id === id)) id = `${slug(installedTitle)}-${Math.random().toString(36).slice(2, 6)}`;
        const profile = list.find((p) => p.id === profileId);
        const setup = profile ? launcherSetup(profile) : { env: [], wrappers: [], args: '' };
        launcher.games.push({ id, title: installedTitle, command: `${plan.runnerCommand} ${shellQuote(exe)}`, cwd: exe.slice(0, exe.lastIndexOf('/')), cover: '', env: plan.env, wrappers: setup.wrappers, args: setup.args });
        await custom.save(launcher);
        if (profile) assignments.set(`custom-${LAUNCHER_ID}:${id}`, profile.id);
        toast(`${installedTitle} was added to your launchers.`);
        location.hash = `#/launchers/custom-${LAUNCHER_ID}/${id}`;
      } catch (err) {
        toast(String(err), 'err', 8000);
      }
    }
  });
};
