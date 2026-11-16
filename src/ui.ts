import type { AvatarInfo } from './api';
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

/** Round avatar: uploaded image, Gravatar, or the generated penguin used on the website. */
export const avatarHtml = (a: AvatarInfo | undefined, name: string, cls = 'h-11 w-11'): string => {
  if (a?.url) {
    const src = a.url.startsWith('/') ? settings.get().apiUrl.replace(/\/$/, '') + a.url : a.url;
    return `<img src="${esc(src)}" alt="" referrerpolicy="no-referrer" class="${cls} rounded-full bg-slate-800 object-cover">`;
  }
  if (!a) {
    return `<span class="grid ${cls} place-items-center rounded-full bg-gradient-to-br from-violet-500 to-purple-700 text-lg font-bold text-white">${esc((name || '?')[0].toUpperCase())}</span>`;
  }
  const extra = [
    '',
    `<path d="M20 14 Q32 -2 44 14 Z" fill="${a.body}"/><rect x="17" y="13" width="30" height="3" rx="1.5" fill="#f8fafc" opacity=".85"/>`,
    '<rect x="21" y="17" width="9" height="7" rx="3" fill="none" stroke="#f8fafc" stroke-width="1.6"/><rect x="34" y="17" width="9" height="7" rx="3" fill="none" stroke="#f8fafc" stroke-width="1.6"/><path d="M30 20 H34" stroke="#f8fafc" stroke-width="1.6"/>',
    `<path d="M32 33 L24 30 L24 38 Z M32 33 L40 30 L40 38 Z" fill="${a.body}"/><circle cx="32" cy="33" r="2" fill="#f8fafc"/>`,
  ][a.accessory] ?? '';
  return `<svg viewBox="0 0 64 64" aria-hidden="true" class="${cls} rounded-full" style="background:radial-gradient(circle at 30% 20%,${a.body},${a.bg})">
    <ellipse cx="32" cy="38" rx="17" ry="20" fill="#0b1020"/><ellipse cx="32" cy="42" rx="11" ry="14" fill="#f8fafc"/><circle cx="32" cy="22" r="12" fill="#0b1020"/>
    <circle cx="27" cy="20" r="3.2" fill="#fff"/><circle cx="37" cy="20" r="3.2" fill="#fff"/><circle cx="27.6" cy="20.4" r="1.4" fill="#0b1020"/><circle cx="36.4" cy="20.4" r="1.4" fill="#0b1020"/>
    <path d="M28 25 L32 30 L36 25 Z" fill="#f59e0b"/><ellipse cx="24" cy="57" rx="6" ry="2.6" fill="#f59e0b"/><ellipse cx="40" cy="57" rx="6" ry="2.6" fill="#f59e0b"/>
    <path d="M15 36 Q10 46 17 53 Q18 44 18 38 Z M49 36 Q54 46 47 53 Q46 44 46 38 Z" fill="#0b1020"/>${extra}
    <path d="M20 10 Q32 2 44 10" stroke="${a.body}" stroke-width="4" fill="none" stroke-linecap="round"/></svg>`;
};

/** "12.5 h" or "40 min", plus the last session date; empty when the game was never played. */
export const playtimeText = (minutes: number, lastPlayed: number): string => {
  if (minutes <= 0 && lastPlayed <= 0) return '';
  const time = minutes >= 60 ? `${Math.round(minutes / 6) / 10} h` : minutes > 0 ? `${minutes} min` : '';
  const last = lastPlayed > 0 ? `last ${new Date(lastPlayed * 1000).toLocaleDateString()}` : '';
  return [time, last].filter(Boolean).join(' · ');
};
