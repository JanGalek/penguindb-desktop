import { performance, system, type PerformanceAction, type PerformanceTool } from '../api';
import { esc, pageHeader, toast } from '../ui';
import type { View } from './types';

const groups = ['Performance', 'Display & visuals', 'Monitoring & overlays', 'GPU control', 'Compatibility', 'Recording & streaming'] as const;
const tabs: { id: string; label: string; groups: readonly (typeof groups)[number][] }[] = [
  { id: 'gaming', label: 'Gaming', groups: ['Performance', 'Display & visuals'] },
  { id: 'monitoring', label: 'Monitoring & GPU', groups: ['Monitoring & overlays', 'GPU control'] },
  { id: 'other', label: 'Other', groups: ['Compatibility', 'Recording & streaming'] },
];
const tools: { id: PerformanceTool; group: typeof groups[number]; name: string; description: string; note?: string; url?: string; optIn?: boolean }[] = [
  { id: 'gamemode', group: 'Performance', name: 'GameMode', description: 'Temporarily applies performance optimisations while a game runs.' },
  { id: 'gamescope', group: 'Display & visuals', name: 'Gamescope', description: 'Runs games in a dedicated compositor with scaling and display options.' },
  { id: 'vkbasalt', group: 'Display & visuals', name: 'vkBasalt', description: 'Adds post-processing effects to Vulkan games; it may reduce performance.' },
  { id: 'mangohud', group: 'Monitoring & overlays', name: 'MangoHud', description: 'Shows FPS, frame times and hardware statistics in games.' },
  { id: 'goverlay', group: 'Monitoring & overlays', name: 'Goverlay', description: 'Graphical configuration for MangoHud and other gaming tools.' },
  { id: 'nvtop', group: 'Monitoring & overlays', name: 'nvtop', description: 'Terminal monitor for GPU usage and processes.', optIn: true },
  { id: 'corectrl', group: 'GPU control', name: 'CoreCtrl', description: 'Controls hardware settings using profiles.', note: 'Changing clocks, voltage or fan settings can cause instability. Avoid conflicting GPU profiles with LACT.', url: 'https://gitlab.com/corectrl/corectrl', optIn: true },
  { id: 'lact', group: 'GPU control', name: 'LACT', description: 'Monitors and configures supported AMD, NVIDIA and Intel GPUs.', note: 'GPU tuning can cause instability. Fedora needs the LACT COPR or an upstream RPM; Debian/Ubuntu may need an upstream package. The lactd service requires separate setup and is not enabled here.', url: 'https://github.com/ilya-zlobintsev/LACT#installation', optIn: true },
  { id: 'protontricks', group: 'Compatibility', name: 'Protontricks', description: 'Runs Winetricks for Steam Proton games.', note: 'Requires Steam and Winetricks; native packages are not available in every distribution.', url: 'https://github.com/Matoking/protontricks#installation', optIn: true },
  { id: 'obsvkcapture', group: 'Recording & streaming', name: 'OBS VkCapture', description: 'Captures Vulkan and OpenGL games in OBS Studio.', note: 'Often requires manual installation or an additional repository. Flatpak OBS and games need separate Flatpak components.', url: 'https://github.com/nowrep/obs-vkcapture#readme', optIn: true },
];

const labels: Record<PerformanceAction, string> = { install: 'Install', reinstall: 'Reinstall', update: 'Update' };

export const performanceView: View = async (root) => {
  const status = await performance.status();
  const installed = status.tools.filter((t) => t.installed).map((t) => t.id);
  const updates = new Map<PerformanceTool, boolean | null>();
  let action: PerformanceAction = status.tools.some((t) => t.installed === false) ? 'install' : 'reinstall';
  let chosen: PerformanceTool[] = [];
  let activeTab = tabs[0].id;

  root.innerHTML = `${pageHeader('Gaming tools', 'Install, reinstall and check updates for optional gaming tools.')}
    <div id="performance-wizard" class="max-w-3xl space-y-4">
      <section class="card space-y-4 p-5" data-select>
        <div><h2 class="font-semibold text-white">1. Choose tools</h2>
          <p class="mt-1 text-sm text-gray-400">Detected system: ${esc(status.distro)}</p></div>
        <div class="tabs flex-wrap" role="tablist" aria-label="Gaming tool categories">${tabs.map((tab) => `<button type="button" class="tab" id="tool-tab-${tab.id}" role="tab" data-tool-tab="${tab.id}" aria-controls="tool-panel-${tab.id}" aria-selected="${tab.id === activeTab}" tabindex="${tab.id === activeTab ? '0' : '-1'}">${esc(tab.label)} <span data-tab-count="${tab.id}"></span></button>`).join('')}</div>
        <div class="space-y-2" data-tools></div>
        <p class="text-xs text-gray-400" data-selected-total aria-live="polite"></p>
        <p class="text-xs text-gray-500">Package status refers to the host package manager. Host tools may need additional setup in Flatpak launchers or for 32-bit games. Availability varies by distribution and enabled repositories.</p>
        ${status.manager ? `<div class="flex flex-wrap items-center gap-3">
          <button class="btn btn-ghost" data-check ${installed.length ? '' : 'disabled'}>Check for updates</button>
          <span class="text-xs text-gray-500" data-check-status>${status.manager === 'dnf' ? 'Refreshes Fedora repository metadata.' : status.manager === 'apt' ? 'Uses existing package metadata; refresh it with your system package manager first.' : 'Uses existing package metadata, which may be stale; do not refresh it without a full system upgrade.'}</span>
        </div>
        ${status.manager === 'pacman' ? `<p class="text-xs text-amber-300">${status.distro.toLowerCase().includes('cachy') ? 'CachyOS uses the Arch pacman workflow here.' : 'Arch-family updates must be applied as a full system upgrade outside PenguinDB.'} Reinstalling is blocked if an update is available or the package is outside configured repositories. vkBasalt may require a separate repository.</p>` : ''}
        <div class="flex flex-wrap items-end gap-3"><label class="text-xs text-gray-400">Action
          <select class="field mt-1 block" data-action><option value="install">Install</option><option value="reinstall">Reinstall</option>${status.manager === 'pacman' ? '' : '<option value="update">Update</option>'}</select></label>
          <button class="btn btn-primary" data-next>Review</button></div>
        <p class="hidden text-sm text-red-300" data-selection-error></p>` : `<p class="text-sm text-amber-300">${status.distro.toLowerCase().includes('steamos') ? 'SteamOS is immutable; this wizard does not change host packages. Install gaming tools using a SteamOS-compatible method.' : 'Automatic package management is not supported on this distribution or immutable system. Use your distribution’s instructions.'}</p>`}
      </section>
      <section class="card hidden space-y-3 p-5" data-review>
        <h2 class="font-semibold text-white" data-review-title></h2>
        <p class="text-sm text-gray-200" data-review-tools></p>
        <p class="text-sm text-gray-400">The package manager may install dependencies and needs administrator authentication. No launcher settings will be changed.</p>
        <pre class="overflow-x-auto rounded-lg bg-dark-800 p-3 font-mono text-xs text-gray-300" data-command></pre>
        <div class="flex flex-wrap gap-3"><button class="btn btn-primary" data-run>Confirm</button><button class="btn btn-ghost" data-back>Back</button></div>
        <p class="text-sm text-gray-400" data-progress aria-live="polite"></p>
        <pre class="hidden whitespace-pre-wrap break-words rounded-lg border border-red-500/40 bg-red-500/10 p-3 text-xs text-red-300" data-error></pre>
      </section>
      <section class="card hidden space-y-3 p-5" data-done>
        <h2 class="font-semibold text-white">3. Operation complete</h2>
        <p class="text-sm text-gray-400">The selected packages are installed; some tools require additional setup. GameMode, MangoHud, Gamescope and OBS Game Capture can be enabled in an environment profile.</p>
        <a href="#/environment" class="btn btn-primary">Open environment profiles</a>
        <button class="btn btn-ghost" data-refresh>Check again</button>
      </section>
    </div>`;
  const wizard = root.querySelector<HTMLElement>('#performance-wizard')!;
  const select = wizard.querySelector<HTMLElement>('[data-select]')!;
  const review = wizard.querySelector<HTMLElement>('[data-review]')!;
  const done = wizard.querySelector<HTMLElement>('[data-done]')!;
  const progress = wizard.querySelector<HTMLElement>('[data-progress]')!;
  const error = wizard.querySelector<HTMLElement>('[data-error]')!;
  const checkStatus = wizard.querySelector<HTMLElement>('[data-check-status]');
  const selectionError = wizard.querySelector<HTMLElement>('[data-selection-error]');
  const actionInput = wizard.querySelector<HTMLSelectElement>('[data-action]');

  const updateCounts = () => {
    let total = 0;
    for (const tab of tabs) {
      const count = wizard.querySelectorAll(`#tool-panel-${tab.id} input:checked`).length;
      total += count;
      wizard.querySelector<HTMLElement>(`[data-tab-count="${tab.id}"]`)!.textContent = `· ${count}`;
    }
    wizard.querySelector<HTMLElement>('[data-selected-total]')!.textContent = `${total} selected across all tabs.`;
  };
  const activateTab = (id: string) => {
    if (!tabs.some((tab) => tab.id === id)) return;
    activeTab = id;
    for (const tab of tabs) {
      const selected = tab.id === id;
      const button = wizard.querySelector<HTMLButtonElement>(`[data-tool-tab="${tab.id}"]`)!;
      button.setAttribute('aria-selected', String(selected));
      button.tabIndex = selected ? 0 : -1;
      const panel = wizard.querySelector<HTMLElement>(`#tool-panel-${tab.id}`)!;
      panel.hidden = !selected;
    }
  };
  const renderTools = (preserve = false) => {
    const checked = new Set([...wizard.querySelectorAll<HTMLInputElement>('[data-tools] input:checked')].map((input) => input.value));
    const renderTool = (tool: typeof tools[number]) => {
      const state = status.tools.find((t) => t.id === tool.id)!;
      const available = updates.get(tool.id);
      const eligible = action === 'install' ? state.installed === false : action === 'reinstall' ? state.installed === true : state.installed === true && available === true;
      const packageStatus = state.installed === null ? 'Package status unavailable' : state.installed ? 'Installed package' : 'Package not installed';
      const commandStatus = state.commandAvailable === null ? '' : state.commandAvailable ? ' · command found on PATH' : ' · command not found on PATH';
      const updateStatus = available === undefined ? '' : available === null ? ' · no repository candidate; check manually' : available ? ' · update available' : ' · no update found';
      return `<div class="rounded-xl border border-white/10 p-4"><label class="flex items-start gap-3">
        <input type="checkbox" value="${tool.id}" ${eligible ? (preserve ? checked.has(tool.id) : !tool.optIn) ? 'checked' : '' : 'disabled'} class="mt-1 h-4 w-4 accent-purple-500">
        <span><span class="font-medium text-white">${tool.name}</span>
          <span class="ml-2 text-xs text-gray-400">${esc(packageStatus + commandStatus + updateStatus)}</span>
          <span class="mt-1 block text-sm text-gray-400">${esc(tool.description)}</span>
          ${tool.note ? `<span class="mt-1 block text-xs text-amber-300">${esc(tool.note)}</span>` : ''}</span></label>
          ${tool.url ? `<button type="button" class="ml-7 mt-2 text-xs text-purple-300 underline" data-url="${esc(tool.url)}">Installation and setup instructions</button>` : ''}</div>`;
    };
    wizard.querySelector<HTMLElement>('[data-tools]')!.innerHTML = tabs.map((tab) => `<div id="tool-panel-${tab.id}" role="tabpanel" aria-labelledby="tool-tab-${tab.id}" class="space-y-4" ${tab.id === activeTab ? '' : 'hidden'}>${tab.groups.map((group) => `<section class="space-y-2"><h3 class="eyebrow pt-2">${esc(group)}</h3>${tools.filter((tool) => tool.group === group).map(renderTool).join('')}</section>`).join('')}</div>`).join('');
    updateCounts();
  };
  if (actionInput) {
    actionInput.value = action;
    actionInput.addEventListener('change', () => {
      action = actionInput.value as PerformanceAction;
      selectionError?.classList.add('hidden');
      renderTools();
    });
  }
  renderTools();

  wizard.addEventListener('change', (event) => {
    if ((event.target as HTMLElement).matches('[data-tools] input[type="checkbox"]')) updateCounts();
  });
  wizard.addEventListener('keydown', (event) => {
    const tab = (event.target as HTMLElement).closest<HTMLElement>('[data-tool-tab]');
    if (!tab || !['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(event.key)) return;
    event.preventDefault();
    const index = tabs.findIndex((item) => item.id === tab.dataset.toolTab);
    const next = event.key === 'Home' ? 0 : event.key === 'End' ? tabs.length - 1 : (index + (event.key === 'ArrowRight' ? 1 : -1) + tabs.length) % tabs.length;
    activateTab(tabs[next].id);
    wizard.querySelector<HTMLButtonElement>(`[data-tool-tab="${tabs[next].id}"]`)!.focus();
  });
  wizard.addEventListener('click', async (event) => {
    const target = event.target as HTMLElement;
    const url = target.closest<HTMLElement>('[data-url]')?.dataset.url;
    const tab = target.closest<HTMLElement>('[data-tool-tab]')?.dataset.toolTab;
    if (tab) {
      activateTab(tab);
    } else if (url) {
      try { await system.openUrl(url); } catch (err) { toast(String(err), 'err'); }
    } else if (target.closest('[data-check]') && status.manager && checkStatus) {
      const button = wizard.querySelector<HTMLButtonElement>('[data-check]')!;
      button.disabled = true;
      select.inert = true;
      checkStatus.textContent = 'Checking package repositories…';
      try {
        const result = await performance.checkUpdates(status.manager, installed);
        if (!wizard.isConnected) return;
        updates.clear();
        result.forEach((item) => updates.set(item.id, item.available));
        checkStatus.textContent = status.manager === 'dnf' ? 'Checked against refreshed repository metadata.' : 'Checked against existing package metadata; it may be out of date.';
        renderTools(true);
      } catch (err) {
        if (!wizard.isConnected) return;
        updates.clear();
        renderTools(true);
        checkStatus.textContent = `Update check failed: ${String(err)}`;
      } finally {
        button.disabled = false;
        select.inert = false;
      }
    } else if (target.closest('[data-next]') && status.manager && selectionError) {
      chosen = tools.filter((t) => wizard.querySelector<HTMLInputElement>(`input[value="${t.id}"]`)!.checked).map((t) => t.id);
      if (!chosen.length) {
        selectionError.textContent = action === 'update' ? 'Check for updates and select an available update first.' : 'Select at least one eligible tool.';
        selectionError.classList.remove('hidden');
        return;
      }
      const button = wizard.querySelector<HTMLButtonElement>('[data-next]')!;
      button.disabled = true;
      select.inert = true;
      try {
        const command = await performance.plan(status.manager, action, chosen);
        if (!wizard.isConnected) return;
        selectionError.classList.add('hidden');
        error.classList.add('hidden');
        review.querySelector<HTMLElement>('[data-review-title]')!.textContent = `2. Review ${labels[action].toLowerCase()}`;
        review.querySelector<HTMLElement>('[data-review-tools]')!.textContent = `Selected: ${tools.filter((tool) => chosen.includes(tool.id)).map((tool) => tool.name).join(', ')}`;
        review.querySelector<HTMLElement>('[data-command]')!.textContent = command;
        review.querySelector<HTMLElement>('[data-run]')!.textContent = `Confirm and ${labels[action].toLowerCase()}`;
        review.classList.remove('hidden');
        select.classList.add('hidden');
      } catch (err) {
        selectionError.textContent = String(err);
        selectionError.classList.remove('hidden');
      } finally {
        button.disabled = false;
        select.inert = false;
      }
    } else if (target.closest('[data-back]')) {
      review.classList.add('hidden');
      select.classList.remove('hidden');
    } else if (target.closest('[data-run]') && status.manager && chosen.length) {
      const buttons = review.querySelectorAll<HTMLButtonElement>('button');
      buttons.forEach((button) => { button.disabled = true; });
      error.classList.add('hidden');
      progress.textContent = 'Working… Approve the system authentication prompt and wait for the package manager.';
      try {
        await performance.install(status.manager, action, chosen);
        if (!wizard.isConnected) return;
        review.classList.add('hidden');
        done.classList.remove('hidden');
      } catch (err) {
        if (!wizard.isConnected) return;
        error.textContent = String(err);
        error.classList.remove('hidden');
      } finally {
        progress.textContent = '';
        buttons.forEach((button) => { button.disabled = false; });
      }
    } else if (target.closest('[data-refresh]')) {
      void Promise.resolve(performanceView(root, [])).catch((err) => toast(String(err), 'err'));
    }
  });
};
