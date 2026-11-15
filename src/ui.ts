import { settings } from './settings';
export const esc = (value: unknown): string =>
  String(value ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]!);

const tiers: Record<string, string> = {
  native: 'text-tier-native border-tier-native/40 bg-tier-native/10',
  platinum: 'text-tier-platinum border-tier-platinum/40 bg-tier-platinum/10',
  gold: 'text-tier-gold border-tier-gold/40 bg-tier-gold/10',
  silver: 'text-tier-silver border-tier-silver/40 bg-tier-silver/10',
  bronze: 'text-tier-bronze border-tier-bronze/40 bg-tier-bronze/10',
  borked: 'text-tier-borked border-tier-borked/40 bg-tier-borked/10',
};

export const ratingBadge = (rating: string | null): string => {
  const raw = (rating ?? '').toLowerCase();
  const key = raw === 'broken' ? 'borked' : raw;
  const cls = tiers[key] ?? 'text-gray-400 border-gray-700 bg-gray-800/50';
  return `<span class="inline-block whitespace-nowrap rounded-full border px-2.5 py-0.5 text-xs font-semibold capitalize ${cls}">${esc(key || 'No reports')}</span>`;
};

export const errorBox = (message: string): string =>
  `<div class="rounded-xl border border-red-500/40 bg-red-500/10 p-4 text-sm text-red-300">${esc(message)}${
    settings.get().token ? `<div class="mt-3"><button class="btn btn-ghost" data-report-error="${esc(message)}">Report this error</button></div>` : ''
  }</div>`;

export const DRAFT_KEY = 'penguindb.draft';

export const spinner = '<div class="grid gap-3 py-2"><div class="skeleton h-16"></div><div class="skeleton h-16"></div><div class="skeleton h-16"></div></div>';

export const pageHeader = (title: string, subtitle: string, actions = ''): string =>
  `<header class="mb-7 flex flex-wrap items-end justify-between gap-4"><div><h1 class="page-title">${esc(title)}</h1><p class="page-sub">${esc(subtitle)}</p></div>${actions}</header>`;

export const toast = (message: string, kind: 'ok' | 'err' = 'ok', ms = 4500): void => {
  let stack = document.querySelector('.toast-stack');
  if (!stack) {
    stack = document.createElement('div');
    stack.className = 'toast-stack';
    document.body.append(stack);
  }
  const el = document.createElement('div');
  el.className = `toast toast-${kind}`;
  el.textContent = message;
  stack.append(el);
  setTimeout(() => el.remove(), ms);
};

/** Lets a modal dialog be moved by its `[data-drag]` header. */
export const makeDraggable = (dialog: HTMLElement): void => {
  let x = 0;
  let y = 0;
  dialog.addEventListener('pointerdown', (e) => {
    const handle = (e.target as HTMLElement).closest('[data-drag]');
    if (!handle || (e.target as HTMLElement).closest('button, input, select')) return;
    const startX = e.clientX - x;
    const startY = e.clientY - y;
    const move = (m: PointerEvent) => {
      x = m.clientX - startX;
      y = m.clientY - startY;
      dialog.style.transform = `translate(${x}px, ${y}px)`;
    };
    const up = () => {
      window.removeEventListener('pointermove', move);
      window.removeEventListener('pointerup', up);
    };
    window.addEventListener('pointermove', move);
    window.addEventListener('pointerup', up);
  });
};

/** Extracts winetricks verbs from the free-text field of a report. */
export const winetricksVerbs = (text: unknown): string[] => [...new Set(String(text ?? '').split(/[\s,;]+/).filter((v) => /^[a-z0-9][a-z0-9_.-]*$/i.test(v)))];
