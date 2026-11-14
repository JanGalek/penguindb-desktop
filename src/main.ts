import './styles.css';
import { esc } from './ui';
import { environmentView, gameView, gamesView, launchersView, runnersView, settingsView, View } from './views';

const nav = [
  { path: 'games', label: 'Games', icon: 'M6 12h4m-2-2v4m7-1h.01M18 11h.01M17.3 5H6.7a4 4 0 0 0-3.9 3.1l-1.6 7A3 3 0 0 0 4.1 19c.8 0 1.5-.4 2-1l1.2-1.5h9.4L18 18c.5.6 1.2 1 2 1a3 3 0 0 0 2.9-3.9l-1.6-7A4 4 0 0 0 17.3 5z', view: gamesView },
  { path: 'launchers', label: 'Launchers', icon: 'M4.5 16.5c-1.5 1.3-2 5-2 5s3.7-.5 5-2c.7-.8.7-2.1-.1-2.9a2.2 2.2 0 0 0-2.9-.1zM12 15l-3-3a22 22 0 0 1 2-3.9A12.9 12.9 0 0 1 22 2c0 2.7-.8 7.5-6 11a22 22 0 0 1-4 2z', view: launchersView },
  { path: 'runners', label: 'Runners', icon: 'M5 3l14 9-14 9V3z', view: runnersView },
  { path: 'environment', label: 'Environment', icon: 'M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6zm7.4-3a7.4 7.4 0 0 0-.1-1.2l2-1.5-2-3.4-2.3.9a7.6 7.6 0 0 0-2-1.2L14.7 3h-4l-.4 2.6a7.6 7.6 0 0 0-2 1.2l-2.3-.9-2 3.4 2 1.5a7.4 7.4 0 0 0 0 2.4l-2 1.5 2 3.4 2.3-.9c.6.5 1.3.9 2 1.200l.4 2.6h4l.4-2.6c.7-.3 1.4-.7 2-1.200l2.3.9 2-3.4-2-1.5c.1-.4.1-.8.1-1.200z', view: environmentView },
  { path: 'settings', label: 'Settings', icon: 'M4 6h16M4 12h16M4 18h16', view: settingsView },
];

const app = document.getElementById('app')!;
app.innerHTML = `
  <aside class="flex w-56 shrink-0 flex-col border-r border-dark-700 bg-dark-800/60 p-3">
    <a href="#/games" class="mb-4 flex items-center gap-2.5 px-2 py-2 text-lg font-bold text-white">
      <span class="grid h-8 w-8 place-items-center rounded-lg bg-purple-600">🐧</span>PenguinDB
    </a>
    <nav class="space-y-1">${nav.map((n) => `
      <a data-nav="${n.path}" href="#/${n.path}" class="flex items-center gap-3 rounded-xl border border-transparent px-3 py-2 text-sm font-medium text-gray-300 transition-colors hover:bg-dark-700">
        <svg class="h-4 w-4 text-gray-500" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="${n.icon}"/></svg>${esc(n.label)}
      </a>`).join('')}</nav>
    <p class="mt-auto px-2 text-xs text-gray-600">v0.1.0</p>
  </aside>
  <main id="view" class="min-w-0 flex-1 overflow-y-auto p-8"></main>`;

const root = document.getElementById('view')!;

async function route(): Promise<void> {
  const [section = 'games', ...params] = location.hash.replace(/^#\/?/, '').split('/').map(decodeURIComponent);
  const item = nav.find((n) => n.path === section) ?? nav[0];
  const view: View = section === 'games' && params.length ? gameView : item.view;

  document.querySelectorAll<HTMLElement>('[data-nav]').forEach((a) => {
    const on = a.dataset.nav === item.path;
    a.classList.toggle('bg-purple-600/25', on);
    a.classList.toggle('text-white', on);
    a.classList.toggle('border-purple-500/40', on);
    a.classList.toggle('text-gray-300', !on);
  });
  root.scrollTop = 0;
  await view(root, params);
}

window.addEventListener('hashchange', route);
route();
