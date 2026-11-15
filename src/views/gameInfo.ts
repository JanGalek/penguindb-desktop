import { api, GameDetail, system } from '../api';
import { esc, ratingBadge, toast } from '../ui';

const fact = (label: string, values: (string | null | undefined)[] | string | null | undefined): string => {
  const list = (Array.isArray(values) ? values : [values]).filter((v): v is string => !!v);
  return list.length ? `<div><dt class="eyebrow">${label}</dt><dd class="mt-1 text-sm text-gray-200">${list.map(esc).join(', ')}</dd></div>` : '';
};

const OS_LABELS: Record<string, string> = { linux: 'Linux', windows: 'Windows', mac: 'macOS' };

const requirements = (req: GameDetail['requirements']): string => {
  if (!req) return '';
  const blocks = Object.entries(req.platforms).map(([os, tiers]) => {
    const rows = Object.entries(tiers).map(([tier, specs]) => `
      <div><p class="mb-1 text-xs font-semibold capitalize text-violet-300">${esc(tier)}</p>
        <ul class="space-y-0.5 text-xs text-gray-400">${Object.entries(specs).map(([k, v]) => `<li><span class="uppercase text-gray-500">${esc(k)}</span> ${esc(String(v))}<span data-check="${esc(os)}|${esc(tier)}|${esc(k)}"></span></li>`).join('')}</ul></div>`).join('');
    return `<div class="space-y-2"><h4 class="text-sm font-semibold text-white">${OS_LABELS[os] ?? esc(os)}</h4><div class="grid gap-3 sm:grid-cols-2">${rows}</div></div>`;
  });
  return blocks.length ? `<section class="card space-y-4 p-5"><div class="flex items-center justify-between gap-3"><h3 class="eyebrow">System requirements</h3><span data-check-note class="text-xs text-gray-500"></span></div><div class="grid gap-5 lg:grid-cols-2">${blocks.join('')}</div></section>` : '';
};

/** Information about a game as shown on the PenguinDB website. */
export const gameInfo = (d: GameDetail): string => {
  const facts = [
    fact('Released', d.releaseDate), fact('Developers', d.developers), fact('Publishers', d.publishers), fact('Genres', d.genres),
    fact('Themes', d.themes), fact('Modes', d.modes), fact('Platforms', d.platforms), fact('Engine', d.engines),
    fact('Score', d.score === null ? null : `${d.score} / 10`),
  ].join('');
  const about = d.summary || d.storyline;
  if (!about && !facts && !d.requirements && !d.protonTier) return '';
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
    </div>`;
};

/** Makes the "open in browser" buttons inside the container work. */
export const wireExternalLinks = (box: HTMLElement): void => {
  box.addEventListener('click', (e) => {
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
