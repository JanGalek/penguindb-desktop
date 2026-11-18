import './styles.css';
import { installControls } from './controls';
import { installLog } from './log';

installLog();
import { getCurrentWindow } from '@tauri-apps/api/window';
import { DRAFT_KEY, errorBox, esc } from './ui';
import { mountUpdater } from './updater';
import { syncSystem } from './systemSync';
import { initRunnerSync } from './runnerSync';
import { openRunnerMigration, runnerSharing } from './runnerMigration';
import { environmentView, homeView, installView, gameView, launcherGameView, gamesView, launchersView, runnersView, settingsView, systemView, performanceView, View } from './views';

const nav = [
  { path: 'home', label: 'Home', icon: 'M3 11l9-8 9 8M5 10v10h5v-6h4v6h5V10', view: homeView },
  { path: 'games', label: 'Games', icon: 'M6 12h4m-2-2v4m7-1h.01M18 11h.01M17.3 5H6.7a4 4 0 0 0-3.9 3.1l-1.6 7A3 3 0 0 0 4.1 19c.8 0 1.5-.4 2-1l1.2-1.5h9.4L18 18c.5.6 1.2 1 2 1a3 3 0 0 0 2.9-3.9l-1.6-7A4 4 0 0 0 17.3 5z', view: gamesView },
  { path: 'launchers', label: 'Launchers', icon: 'M4.5 16.5c-1.5 1.3-2 5-2 5s3.7-.5 5-2c.7-.8.7-2.1-.1-2.9a2.2 2.2 0 0 0-2.9-.1zM12 15l-3-3a22 22 0 0 1 2-3.9A12.9 12.9 0 0 1 22 2c0 2.7-.8 7.5-6 11a22 22 0 0 1-4 2z', view: launchersView },
  { path: 'install', label: 'Install', icon: 'M12 3v12m0 0-4-4m4 4 4-4M4 17v3h16v-3', view: installView },
  { path: 'runners', label: 'Runners', icon: 'M5 3l14 9-14 9V3z', view: runnersView },
  { path: 'environment', label: 'Environment', icon: 'M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6zm7.4-3a7.4 7.4 0 0 0-.1-1.2l2-1.5-2-3.4-2.3.9a7.6 7.6 0 0 0-2-1.2L14.7 3h-4l-.4 2.6a7.6 7.6 0 0 0-2 1.2l-2.3-.9-2 3.4 2 1.5a7.4 7.4 0 0 0 0 2.4l-2 1.5 2 3.4 2.3-.9c.6.5 1.3.9 2 1.200l.4 2.6h4l.4-2.6c.7-.3 1.4-.7 2-1.200l2.3.9 2-3.4-2-1.5c.1-.4.1-.8.1-1.200z', view: environmentView },
  { path: 'performance', label: 'Gaming tools', icon: 'M12 3a9 9 0 1 0 9 9M12 12l6-6M12 8v4h4', view: performanceView },
  { path: 'system', label: 'My system', icon: 'M4 5h16v10H4zM8 19h8M12 15v4', view: systemView },
  { path: 'settings', label: 'Settings', icon: 'M4 6h16M4 12h16M4 18h16', view: settingsView },
];

const app = document.getElementById('app')!;
const icon = (d: string) => `<svg class="h-3.5 w-3.5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="${d}"/></svg>`;
app.className = 'app-bg flex h-screen flex-col';
app.innerHTML = `
  <header class="titlebar" data-tauri-drag-region>
    <span class="pointer-events-none flex items-center gap-2 text-xs font-semibold text-gray-300"><img src="/logo.png" alt="" class="h-4 w-4">PenguinDB</span>
    <span class="flex-1" data-tauri-drag-region></span>
    <button class="wbtn" data-win="min" title="Minimize">${icon('M5 12h14')}</button>
    <button class="wbtn" data-win="max" title="Maximize">${icon('M5 5h14v14H5z')}</button>
    <button class="wbtn wbtn-close" data-win="close" title="Close">${icon('M6 6l12 12M18 6 6 18')}</button>
  </header>
  <div class="flex min-h-0 flex-1">
  <aside class="m-3 mr-0 mt-3 flex w-60 shrink-0 flex-col rounded-2xl border border-white/[0.07] bg-white/[0.03] p-3 backdrop-blur">
    <a href="#/home" class="mb-5 flex items-center gap-3 px-2 py-2">
      <img src="/logo.png" alt="" class="h-10 w-10 rounded-xl shadow-lg shadow-purple-900/40">
      <span class="leading-tight"><span class="block text-base font-bold text-white">PenguinDB</span><span class="block text-[11px] text-gray-500">Desktop companion</span></span>
    </a>
    <p class="eyebrow mb-2 px-3">Menu</p>
    <nav class="space-y-1">${nav.map((n) => `
      <a data-nav="${n.path}" href="#/${n.path}" class="group relative flex items-center gap-3 rounded-xl px-3 py-2.5 text-sm font-medium text-gray-400 transition-colors hover:bg-white/5 hover:text-white">
        <span class="absolute left-0 top-1/2 h-5 w-1 -translate-y-1/2 rounded-r-full bg-violet-400 opacity-0 transition-opacity" data-bar></span>
        <svg class="h-[18px] w-[18px]" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="${n.icon}"/></svg>${esc(n.label)}
      </a>`).join('')}</nav>
    <div class="mt-auto px-3" id="updater"></div>
  </aside>
  <main id="view" class="min-w-0 flex-1 overflow-y-auto p-8"></main>
  </div>`;

document.querySelector('.titlebar')!.addEventListener('click', (e) => {
  const win = getCurrentWindow();
  const kind = (e.target as HTMLElement).closest<HTMLElement>('[data-win]')?.dataset.win;
  if (kind === 'min') void win.minimize();
  else if (kind === 'max') void win.toggleMaximize();
  else if (kind === 'close') void win.close();
});
document.querySelector('.titlebar')!.addEventListener('dblclick', (e) => {
  if (!(e.target as HTMLElement).closest('[data-win]')) void getCurrentWindow().toggleMaximize();
});

installControls();

const root = document.getElementById('view')!;

document.addEventListener('click', (e) => {
  const message = (e.target as HTMLElement).closest<HTMLElement>('[data-report-error]')?.dataset.reportError;
  if (message === undefined) return;
  sessionStorage.setItem(DRAFT_KEY, `Error shown in the app (${location.hash || '#/home'}):\n${message}`);
  if (location.hash === '#/settings') void route();
  else location.hash = '#/settings';
});

async function route(): Promise<void> {
  const [section = 'home', ...params] = location.hash.replace(/^#\/?/, '').split('/').map(decodeURIComponent);
  const item = nav.find((n) => n.path === section) ?? nav[0];
  const view: View = params.length && section === 'games' ? gameView : params.length > 1 && section === 'launchers' ? launcherGameView : item.view;

  document.querySelectorAll<HTMLElement>('[data-nav]').forEach((a) => {
    const on = a.dataset.nav === item.path;
    a.classList.toggle('bg-violet-500/15', on);
    a.classList.toggle('text-white', on);
    a.classList.toggle('text-gray-400', !on);
    a.querySelector('[data-bar]')!.classList.toggle('opacity-0', !on);
  });
  root.scrollTop = 0;
  try {
    await view(root, params);
  } catch (err) {
    root.innerHTML = errorBox(String(err));
  }
}

void mountUpdater(document.getElementById('updater')!);
void syncSystem();
initRunnerSync();
window.addEventListener('hashchange', route);
route();
if (!runnerSharing.decided()) void openRunnerMigration().then(() => {
  if (location.hash === '#/runners') void route();
});
