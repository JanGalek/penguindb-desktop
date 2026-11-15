import { api, Extras, GameDetail, system } from '../api';
import { esc, ratingBadge, toast } from '../ui';
import { openLightbox } from './lightbox';

const fact = (label: string, values: (string | null | undefined)[] | string | null | undefined): string => {
  const list = (Array.isArray(values) ? values : [values]).filter((v): v is string => !!v);
  return list.length ? `<div><dt class="eyebrow">${label}</dt><dd class="mt-1 text-sm text-gray-200">${list.map(esc).join(', ')}</dd></div>` : '';
};

const OS_LABELS: Record<string, string> = { linux: 'Linux', windows: 'Windows', mac: 'macOS' };

const OS_ORDER = ['linux', 'windows', 'mac'];

const requirements = (req: GameDetail['requirements']): string => {
  if (!req || typeof req.platforms !== 'object' || !req.platforms) return '';
  const oses = Object.keys(req.platforms).sort((a, b) => (OS_ORDER.indexOf(a) + 1 || 99) - (OS_ORDER.indexOf(b) + 1 || 99));
  if (!oses.length) return '';
  const panel = (os: string, i: number) => {
    const rows = Object.entries(req.platforms[os]).map(([tier, specs]) => `
      <div><p class="mb-1 text-xs font-semibold capitalize text-violet-300">${esc(tier)}</p>
        <ul class="space-y-0.5 text-xs text-gray-400">${Object.entries(specs).map(([k, v]) => `<li><span class="uppercase text-gray-500">${esc(k)}</span> ${esc(String(v))}<span data-check="${esc(os)}|${esc(tier)}|${esc(k)}"></span></li>`).join('')}</ul></div>`).join('');
    return `<div data-req-panel="${esc(os)}" class="grid gap-3 sm:grid-cols-2" ${i ? 'hidden' : ''}>${rows}</div>`;
  };
  return `<section class="card space-y-4 p-5" data-req>
    <div class="flex items-center justify-between gap-3"><h3 class="eyebrow">System requirements</h3><span data-check-note class="text-xs text-gray-500"></span></div>
    <div class="tabs" role="tablist">${oses.map((os, i) => `<button class="tab" role="tab" aria-selected="${i === 0}" data-req-tab="${esc(os)}">${OS_LABELS[os] ?? esc(os)}</button>`).join('')}</div>
    ${oses.map(panel).join('')}</section>`;
};

/** Information about a game as shown on the PenguinDB website. */
export const gameInfo = (d: GameDetail): string => {
  const facts = [
    fact('Released', d.releaseDate), fact('Developers', d.developers), fact('Publishers', d.publishers), fact('Genres', d.genres),
    fact('Themes', d.themes), fact('Modes', d.modes), fact('Platforms', d.platforms), fact('Engine', d.engines),
    fact('Score', d.score == null ? null : `${d.score} / 10`),
  ].join('');
  
  return `
    <div class="space-y-5">
      <section class="card space-y-4 p-5">
        <div class="flex items-center justify-between gap-3"><h3 class="eyebrow">About</h3>
          <button class="btn btn-ghost btn-sm" data-open-url="${esc(d.url)}">Open on PenguinDB ↗</button></div>
        ${d.summary ? `<p class="whitespace-pre-line text-sm leading-relaxed text-gray-300">${esc(d.summary)}</p>` : ''}
        ${d.storyline ? `<details class="text-sm text-gray-400"><summary class="cursor-pointer text-gray-300 hover:text-white">Storyline</summary><p class="mt-2 whitespace-pre-line leading-relaxed">${esc(d.storyline)}</p></details>` : ''}
        ${facts ? `<dl class="grid grid-cols-2 gap-4 sm:grid-cols-3">${facts}</dl>` : ''}
        ${d.protonTier ? `<div class="flex flex-wrap items-center gap-3 rounded-xl border border-white/10 bg-white/[0.03] p-3"><span class="eyebrow">ProtonDB</span>${ratingBadge(d.protonTier).replace('px-2.5 py-0.5 text-xs', 'px-4 py-1 text-base font-bold uppercase')}${d.protonReports ? `<span class="text-xs text-gray-500">${d.protonReports} reports</span>` : ''}</div>` : ''}
        ${d.website ? `<button class="text-sm text-violet-300 hover:text-violet-200" data-open-url="${esc(d.website)}">Official website ↗</button>` : ''}
      </section>
      ${requirements(d.requirements)}
      <section data-extras class="card space-y-4 p-5" hidden></section>
    </div>`;
};

/** Makes the "open in browser" buttons inside the container work. */
export const wireExternalLinks = (box: HTMLElement): void => {
  box.addEventListener('click', (e) => {
    const tab = (e.target as HTMLElement).closest<HTMLElement>('[data-req-tab]');
    if (tab) {
      const section = tab.closest('[data-req]')!;
      section.querySelectorAll<HTMLElement>('[data-req-tab]').forEach((t) => t.setAttribute('aria-selected', String(t === tab)));
      section.querySelectorAll<HTMLElement>('[data-req-panel]').forEach((p) => (p.hidden = p.dataset.reqPanel !== tab.dataset.reqTab));
      return;
    }
    const url = (e.target as HTMLElement).closest<HTMLElement>('[data-open-url]')?.dataset.openUrl;
    if (url) system.openUrl(url).catch((err) => toast(String(err), 'err'));
  });
};

const MARKS: Record<string, string> = { true: ' <span class="text-emerald-400" title="Your system meets this">✓</span>', false: ' <span class="text-red-400" title="Your system is below this">✗</span>' };

/** Marks each requirement line that the detected system meets or misses. */
export const wireRequirementChecks = async (box: HTMLElement, slug: string): Promise<void> => {
  if (!box.querySelector('[data-check]')) return;
  try {
    const { checks } = await api.checkRequirements(slug, await system.info());
    let any = false;
    box.querySelectorAll<HTMLElement>('[data-check]').forEach((el) => {
      const [os, tier, field] = el.dataset.check!.split('|');
      const v = (checks[os]?.[tier] as Record<string, boolean | null> | undefined)?.[field];
      if (v === true || v === false) {
        el.innerHTML = MARKS[String(v)];
        any = true;
      }
    });
    const note = box.querySelector('[data-check-note]');
    if (note && any) note.textContent = 'Compared with your system';
  } catch {
    /* the comparison is optional */
  }
};

const TABS = [['variants', 'Variants'], ['mods', 'Mods'], ['videos', 'Videos'], ['screenshots', 'Screenshots'], ['guides', 'Guides'], ['articles', 'Articles']] as const;

const gameRow = (g: Extras['variants'][number]): string =>
  `<a href="#/games/${esc(g.slug)}" class="flex items-center gap-3 rounded-xl border border-white/10 bg-white/[0.03] p-2 hover:border-violet-400/50">
    ${g.cover ? `<img src="${esc(g.cover)}" alt="" loading="lazy" referrerpolicy="no-referrer" class="h-14 w-10 rounded object-cover">` : '<div class="h-14 w-10 rounded bg-white/5"></div>'}
    <div class="min-w-0 flex-1"><p class="truncate text-sm text-gray-100">${esc(g.title)}</p><p class="text-xs capitalize text-gray-500">${esc(g.kind)}</p></div>${ratingBadge(g.rating)}</a>`;

const linkRow = (url: string, title: string, sub: string): string =>
  `<button type="button" data-open-url="${esc(url)}" class="block w-full rounded-xl border border-white/10 bg-white/[0.03] p-3 text-left hover:border-violet-400/50"><p class="text-sm text-gray-100">${esc(title)} ↗</p>${sub ? `<p class="mt-1 line-clamp-2 text-xs text-gray-500">${esc(sub)}</p>` : ''}</button>`;

const tabBody = (e: Extras, tab: (typeof TABS)[number][0]): string => {
  switch (tab) {
    case 'variants': return `<div class="grid gap-2 sm:grid-cols-2">${e.variants.map(gameRow).join('')}</div>`;
    case 'mods': return `<div class="grid gap-2 sm:grid-cols-2">${e.mods.map(gameRow).join('')}</div>`;
    case 'videos': return `<div class="grid gap-3 sm:grid-cols-2 lg:grid-cols-3">${e.videos.map((v) => `<button type="button" data-media="video:${e.videos.indexOf(v)}" class="group text-left"><div class="aspect-video overflow-hidden rounded-xl border border-white/10 bg-black/40">${v.thumbnail ? `<img src="${esc(v.thumbnail)}" alt="" loading="lazy" referrerpolicy="no-referrer" class="size-full object-cover group-hover:opacity-80">` : ''}</div><p class="mt-1 truncate text-xs text-gray-400">▶ ${esc(v.title ?? 'Video')}</p></button>`).join('')}</div>`;
    case 'screenshots': return `<div class="grid gap-3 sm:grid-cols-2 lg:grid-cols-3">${e.screenshots.map((s) => `<button type="button" data-media="image:${e.screenshots.indexOf(s)}" class="aspect-video overflow-hidden rounded-xl border border-white/10 bg-black/40"><img src="${esc(s.url)}" alt="${esc(s.title ?? '')}" loading="lazy" referrerpolicy="no-referrer" class="size-full object-cover hover:opacity-80"></button>`).join('')}</div>`;
    case 'guides': return `<div class="space-y-2">${e.guides.map((g) => linkRow(g.url, g.title, `${g.category} · ${g.language} — ${g.excerpt}`)).join('')}</div>`;
    case 'articles': return `<div class="space-y-2">${e.articles.map((a) => linkRow(a.url, a.title, a.excerpt ?? '')).join('')}</div>`;
  }
};

/** Loads variants, mods, videos, screenshots, guides and articles and shows them as tabs. */
export const wireExtras = async (box: HTMLElement, slug: string): Promise<void> => {
  const host = box.querySelector<HTMLElement>('[data-extras]');
  if (!host) return;
  try {
    const e = await api.extras(slug);
    const tabs = TABS.filter(([k]) => e[k].length);
    if (!tabs.length) return;
    let current: (typeof TABS)[number][0] = tabs[0][0];
    const render = () => {
      host.innerHTML = `<div class="tabs flex-wrap" role="tablist">${tabs.map(([k, l]) => `<button class="tab" role="tab" aria-selected="${k === current}" data-extra-tab="${k}">${l} <span class="text-gray-500">${e[k].length}</span></button>`).join('')}</div>${tabBody(e, current)}`;
    };
    host.addEventListener('click', (ev) => {
      const media = (ev.target as HTMLElement).closest<HTMLElement>('[data-media]')?.dataset.media;
      if (media) {
        const [type, n] = media.split(':');
        openLightbox(type === 'video' ? e.videos.map((v) => ({ kind: 'video', url: v.url, title: v.title })) : e.screenshots.map((x) => ({ kind: 'image', url: x.url, title: x.title })), Number(n));
        return;
      }
      const k = (ev.target as HTMLElement).closest<HTMLElement>('[data-extra-tab]')?.dataset.extraTab as typeof current | undefined;
      if (k) {
        current = k;
        render();
      }
    });
    host.hidden = false;
    render();
  } catch {
    /* extras are optional */
  }
};
