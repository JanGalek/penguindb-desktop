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
  const key = (rating ?? '').toLowerCase();
  const cls = tiers[key] ?? 'text-gray-400 border-gray-700 bg-gray-800/50';
  return `<span class="rounded-full border px-2.5 py-0.5 text-xs font-semibold capitalize ${cls}">${esc(rating ?? 'No reports')}</span>`;
};

export const errorBox = (message: string): string =>
  `<div class="rounded-xl border border-red-500/40 bg-red-500/10 p-4 text-sm text-red-300">${esc(message)}</div>`;

export const spinner = '<p class="py-10 text-center text-sm text-gray-500">Loading…</p>';
