import { listen } from '@tauri-apps/api/event';
import { runners, RunnerMigrationPlan, RunnerMigrationProgress, RunnerMigrationSelection } from './api';
import { esc, spinner } from './ui';

const DECIDED = 'penguindb.runnerSharingDecided';
const ENABLED = 'penguindb.runnerSharingEnabled';
export const runnerSharing = {
  decided: () => localStorage.getItem(DECIDED) === 'true',
  enabled: () => localStorage.getItem(ENABLED) === 'true',
  disable: () => localStorage.setItem(ENABLED, 'false'),
};

let active: Promise<boolean> | null = null;

export function openRunnerMigration(): Promise<boolean> {
  if (active) return active;
  active = wizard().finally(() => { active = null; });
  return active;
}

function wizard(): Promise<boolean> {
  return new Promise((resolve) => {
    const dialog = document.createElement('dialog');
    dialog.className = 'report-dialog';
    let working = false;
    let enabled = runnerSharing.enabled();
    const done = () => {
      localStorage.setItem(DECIDED, 'true');
      dialog.close();
      dialog.remove();
      resolve(enabled);
    };
    const frame = (body: string) => { dialog.innerHTML = `<div class="space-y-4 p-6"><h2 class="page-title !text-xl">Shared runners</h2>${body}</div>`; };
    frame(`<p class="text-sm text-gray-300">Use one shared folder for compatible launchers and import existing runners? Choose which copy to use when versions conflict.</p>
      <p class="text-xs text-gray-400">Close launchers and games before migrating. Original backups are retained for safety and use additional disk space.</p>
      <div class="flex flex-wrap gap-2"><button class="btn btn-primary" data-scan>Set up shared runners</button><button class="btn btn-ghost" data-close>Decide later</button></div>`);
    const renderPlan = (plan: RunnerMigrationPlan) => {
      frame(`<p class="text-sm text-gray-300">Choose a source for each runner. Existing shared copies are never overwritten; other original copies are kept.</p>
        <p class="text-xs text-amber-300">Close launchers and games before continuing. Verified originals are replaced by links; hidden backups remain beside the original folders until you remove them manually.</p>
        <div class="max-h-80 space-y-3 overflow-y-auto">${plan.groups.length ? plan.groups.map((g, i) => `
          <label class="block rounded-lg border border-white/10 p-3 text-sm"><span class="font-semibold">${esc(g.name)}</span> <span class="chip">${esc(g.kind)}</span>
          <select class="field mt-2" data-group="${i}">${g.sharedBlocked
            ? '<option value="skip">Skip — shared destination is occupied</option>'
            : `${g.candidates.length === 1 && !g.sharedExists && !g.candidates[0].flatpak ? '' : '<option value="">Choose an option…</option>'}
              ${g.sharedExists ? '<option value="shared">Use existing shared copy</option>' : g.candidates.map((c, j) => `<option value="source:${j}">${esc(c.label)} — ${esc(c.path)}</option>`).join('')}
              <option value="skip">Skip</option>`}</select></label>`).join('') : '<p class="text-sm text-gray-400">No existing runners found. Sharing can still be enabled for future installations.</p>'}</div>
        ${plan.warnings.length ? `<pre class="whitespace-pre-wrap break-words text-xs text-amber-300">${esc(plan.warnings.join('\n'))}</pre>` : ''}
        <label class="flex items-start gap-2 text-sm text-gray-300"><input id="migration-flatpak" type="checkbox" class="mt-1 accent-purple-500"> Grant detected Flatpak launchers persistent per-user read-only access to the shared folder</label>
        <p class="text-xs text-gray-500">Required before replacing a Flatpak original with a link. This changes Flatpak permissions.</p>
        <p data-error class="hidden whitespace-pre-wrap text-sm text-red-300"></p>
        <div class="flex flex-wrap gap-2"><button class="btn btn-primary" data-migrate>Enable and migrate</button><button class="btn btn-ghost" data-close>Decide later</button></div>`);
      dialog.querySelector<HTMLButtonElement>('[data-migrate]')!.onclick = async () => {
        const allowFlatpak = dialog.querySelector<HTMLInputElement>('#migration-flatpak')!.checked;
        const selections: RunnerMigrationSelection[] = [];
        const error = dialog.querySelector<HTMLElement>('[data-error]')!;
        for (const [i, group] of plan.groups.entries()) {
          const value = dialog.querySelector<HTMLSelectElement>(`[data-group="${i}"]`)!.value;
          if (!value) { error.textContent = `Choose an option for ${group.name}.`; error.classList.remove('hidden'); return; }
          if (value === 'skip') continue;
          const candidate = value.startsWith('source:') ? group.candidates[Number(value.slice(7))] : null;
          if (candidate?.flatpak && !allowFlatpak) { error.textContent = `Enable Flatpak access or choose another option for ${group.name}.`; error.classList.remove('hidden'); return; }
          selections.push({ kind: group.kind, name: group.name, source: candidate?.path ?? null });
        }
        enabled = true;
        localStorage.setItem(ENABLED, 'true');
        localStorage.setItem(DECIDED, 'true');
        working = true;
        frame(`<div data-progress class="flex items-center gap-4 rounded-xl border border-violet-400/20 bg-violet-500/10 p-4" role="status">
            <svg class="h-7 w-7 shrink-0 animate-spin text-violet-300 motion-reduce:animate-none" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><circle cx="12" cy="12" r="9" opacity=".2"/><path d="M12 3a9 9 0 0 1 9 9" stroke-linecap="round"/></svg>
            <div><p class="font-semibold text-white">Migrating runners…</p><p class="text-xs text-gray-400">This may take a while. Keep the application open.</p></div>
          </div>
          <div class="space-y-1">
            <div class="flex justify-between text-xs text-gray-400"><span data-progress-label>Estimating progress…</span><span data-progress-percent></span></div>
            <progress data-progress-bar max="100" aria-label="Estimated migration progress" class="h-2 w-full accent-violet-500"></progress>
            <p class="text-xs text-gray-500">Estimated by completed file operations; large files may take longer.</p>
          </div>
          <div><p class="eyebrow mb-2">Migration log</p><ol data-log role="log" aria-live="polite" class="max-h-64 space-y-1 overflow-y-auto rounded-lg border border-white/10 bg-black/20 p-3 font-mono text-xs text-gray-300"></ol></div>
          <div data-result class="space-y-3"></div>`);
        const log = dialog.querySelector<HTMLOListElement>('[data-log]')!;
        const appendLog = (message: string) => {
          const follow = log.scrollHeight - log.scrollTop - log.clientHeight < 30;
          const line = document.createElement('li');
          line.textContent = message;
          log.append(line);
          if (log.children.length > 300) log.firstElementChild?.remove();
          if (follow) log.scrollTop = log.scrollHeight;
        };
        appendLog('Starting migration…');
        const bar = dialog.querySelector<HTMLProgressElement>('[data-progress-bar]')!;
        const progressLabel = dialog.querySelector<HTMLElement>('[data-progress-label]')!;
        const percent = dialog.querySelector<HTMLElement>('[data-progress-percent]')!;
        let finished = false;
        let unlistenLog: (() => void) | undefined;
        let unlistenProgress: (() => void) | undefined;
        try {
          unlistenLog = await listen<string>('runner-migration-progress', ({ payload }) => appendLog(payload));
          unlistenProgress = await listen<RunnerMigrationProgress>('runner-migration-file-progress', ({ payload }) => {
            if (finished) return;
            const value = payload.total ? Math.min(99, Math.floor(payload.completed / payload.total * 100)) : 0;
            bar.value = value;
            percent.textContent = `${value}%`;
            progressLabel.textContent = 'Estimated progress';
          });
          const result = await runners.migrate(selections, allowFlatpak);
          finished = true;
          if (result.errors.length) {
            progressLabel.textContent = 'Finished with errors';
          } else {
            bar.value = 100;
            percent.textContent = '100%';
            progressLabel.textContent = 'Migration complete';
          }
          dialog.querySelector<HTMLElement>('[data-result]')!.innerHTML = `<p class="text-sm text-gray-300">Copied ${result.copied}; created ${result.linked} links.</p>
            ${result.errors.length ? `<h3 class="font-semibold text-red-300">Errors — reopen the wizard to retry</h3><pre class="whitespace-pre-wrap break-words text-xs text-red-300">${esc(result.errors.join('\n'))}</pre>` : ''}
            ${result.warnings.length ? `<h3 class="font-semibold text-amber-300">Warnings and retained backups</h3><pre class="max-h-64 overflow-auto whitespace-pre-wrap break-words text-xs text-amber-300">${esc(result.warnings.join('\n'))}</pre>` : ''}
            <button class="btn btn-primary" data-close>Done</button>`;
        } catch (err) {
          finished = true;
          progressLabel.textContent = 'Migration failed';
          appendLog(`Error: ${String(err)}`);
          dialog.querySelector<HTMLElement>('[data-result]')!.innerHTML = `<p class="whitespace-pre-wrap text-sm text-red-300">${esc(String(err))}</p><p class="text-sm text-gray-400">Reopen the wizard to rescan and retry.</p><button class="btn btn-ghost" data-close>Close</button>`;
        } finally {
          for (const unlisten of [unlistenProgress, unlistenLog]) {
            try { await unlisten?.(); }
            catch (err) { appendLog(`Cannot stop listening for migration updates: ${String(err)}`); }
          }
          dialog.querySelector<HTMLElement>('[data-progress]')!.classList.add('hidden');
          working = false;
        }
      };
    };
    dialog.addEventListener('click', async (event) => {
      const target = event.target as HTMLElement;
      if (target.closest('[data-close]') && !working) done();
      if (target.closest('[data-scan]') && !working) {
        working = true;
        frame(`<p class="text-sm text-gray-300">Looking for existing runners…</p>${spinner}`);
        try { renderPlan(await runners.migrationPlan()); }
        catch (err) { frame(`<p class="whitespace-pre-wrap text-sm text-red-300">${esc(String(err))}</p><button class="btn btn-ghost" data-scan>Retry</button> <button class="btn btn-ghost" data-close>Decide later</button>`); }
        finally { working = false; }
      }
    });
    dialog.addEventListener('cancel', (event) => { event.preventDefault(); if (!working) done(); });
    document.body.append(dialog);
    dialog.showModal();
  });
}
