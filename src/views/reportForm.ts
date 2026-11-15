import { icon } from '../icons';
import { api, reports, ReportOptions, runners, SystemInfo } from '../api';
import { esc, makeDraggable, toast } from '../ui';

const RATINGS = ['broken', 'bronze', 'silver', 'gold', 'platinum'] as const;
type Rating = (typeof RATINGS)[number];

const RATING_LABELS: Record<Rating, string> = {
  platinum: 'Platinum (works out of the box)', gold: 'Gold (works after tweaks)', silver: 'Silver (playable with problems)',
  bronze: 'Bronze (barely playable)', broken: 'Borked (does not work)',
};
const ICONS: Record<string, string> = { yes: '✓', no: '✕', none: '○', needed: icon('wrench'), smooth: icon('zap'), ok: '◐', poor: icon('snail') };

interface Survey { starts: string; tweaks: string; impact: string; performance: string; issues: string[] }

/** Mirrors the server's ReportSurvey::suggest; the server validates the same rule. */
const suggest = (s: Survey): Rating => {
  if (s.starts === 'no') return 'broken';
  let rating: Rating = s.impact === 'unplayable' ? 'bronze' : s.impact === 'significant' ? 'silver' : s.impact === 'minor' ? 'gold' : s.tweaks === 'needed' ? 'gold' : 'platinum';
  if (s.performance === 'poor' && RATINGS.indexOf(rating) > RATINGS.indexOf('silver')) rating = 'silver';
  return rating;
};

const options = (map: Record<string, string>, value: string, blank = ''): string =>
  (blank ? `<option value="">${esc(blank)}</option>` : '') + Object.entries(map).map(([k, v]) => `<option value="${esc(k)}" ${k === value ? 'selected' : ''}>${esc(v)}</option>`).join('');

const label = (text: string, body: string, extra = ''): string => `<label class="block space-y-1.5 ${extra}"><span class="text-sm font-medium text-gray-300">${text}</span>${body}</label>`;

const choices = (name: string, map: Record<string, string>, value: string): string =>
  `<div class="grid gap-2 ${Object.keys(map).length > 2 ? '' : 'sm:grid-cols-2'}">${Object.entries(map).map(([k, v]) => `
    <label class="choice"><input type="radio" name="${name}" value="${esc(k)}" ${k === value ? 'checked' : ''} class="sr-only">
      <span class="choice-body"><span class="text-lg">${ICONS[k] ?? '•'}</span><span class="text-sm">${esc(v)}</span></span></label>`).join('')}</div>`;

const SYSTEM_FIELDS: [keyof SystemInfo, string][] = [
  ['distro', 'Distribution'], ['kernel', 'Kernel'], ['cpu', 'CPU'], ['gpuModel', 'GPU'], ['driverVersion', 'Driver'], ['desktop', 'Desktop'],
];

export interface ReportDefaults {
  slug: string;
  title: string;
  launcher: string;
  launchArgs: string;
  system: SystemInfo;
  platforms?: string[];
}

const OTHER = '__other';

/** Opens the report wizard, which follows the questionnaire on the website. */
export const openReportDialog = async (d: ReportDefaults): Promise<void> => {
  const opts: ReportOptions = await api.reportOptions();
  const mine = (await runners.list().catch(() => [])).flatMap((dir) => dir.runners.map((r) => r.name));
  const linux = !d.platforms?.length || d.platforms.some((p) => /linux/i.test(p));
  const launchers = opts.launchers.filter((l) => l.value !== 'native' || linux);
  const launcher = launchers.some((l) => l.value === d.launcher) ? d.launcher : launchers[0]?.value ?? 'steam';
  const sys = opts.system;

  const dialog = document.createElement('dialog');
  dialog.className = 'report-dialog';
  const steps = ['Setup', 'Does it start?', 'Tweaks and problems', 'Performance', 'Your system', 'Result'];
  dialog.innerHTML = `
    <form method="dialog" class="space-y-5 p-6">
      <header data-drag class="flex cursor-move items-start justify-between gap-4"><div><h2 class="page-title !text-xl">Report compatibility</h2><p class="page-sub">${esc(d.title)}</p></div>
        <button type="button" class="wbtn" data-close aria-label="Close">✕</button></header>
      <div><div class="mb-1 flex justify-between text-xs text-gray-500"><span data-step-name></span><span data-step-count></span></div>
        <div class="h-1.5 overflow-hidden rounded-full bg-white/10"><div data-bar class="h-full rounded-full bg-violet-500 transition-all"></div></div></div>

      <section data-step="setup" class="space-y-4">
        ${label('Launcher', `<select name="launcher" class="field">${options(Object.fromEntries(launchers.map((l) => [l.value, l.label])), launcher)}</select>`)}
        <div data-runner class="grid gap-4 sm:grid-cols-2">
          <div class="space-y-1.5">${label('Runner', `<select name="runnerPick" class="field"><option value="">Choose a runner…</option>${opts.runners.map((r) => `<option value="${esc(r.name)}">${r.recommended ? '★ ' : ''}${esc(r.name)}</option>`).join('')}<option value="${OTHER}">Other…</option></select>`)}
            <input name="runnerName" class="field hidden" placeholder="Runner name" maxlength="100"></div>
          <div class="space-y-1.5">${label('Version', '<select name="versionPick" class="field"><option value="">Choose a version…</option></select>')}
            <input name="runnerVersion" class="field hidden" placeholder="Version" maxlength="100"></div>
        </div>
        ${mine.length ? `<div data-runner><p class="mb-1.5 text-xs text-gray-500">Installed on this machine</p><div class="flex flex-wrap gap-1.5">${mine.map((n) => `<button type="button" class="chip" data-mine="${esc(n)}">${esc(n)}</button>`).join('')}</div></div>` : ''}
        ${label('Launch options', `<input name="launchArgs" class="field font-mono text-xs" maxlength="500" placeholder="e.g. gamemoderun %command%" value="${esc(d.launchArgs)}">`)}
      </section>

      <section data-step="starts" hidden>${choices('starts', opts.survey.starts, 'yes')}</section>

      <section data-step="tweaks" hidden class="space-y-4">
        <div><p class="mb-1.5 text-sm font-medium text-gray-300">Did you have to tweak anything?</p>${choices('tweaks', opts.survey.tweaks, 'none')}</div>
        <fieldset><legend class="mb-1.5 text-sm font-medium text-gray-300">Problems you noticed <span class="text-xs text-gray-500">(optional)</span></legend>
          <div class="grid gap-x-4 gap-y-1.5 sm:grid-cols-2">${Object.entries(opts.survey.issues).map(([k, v]) => `<label class="flex items-center gap-2 text-sm text-gray-300"><input type="checkbox" name="issues" value="${esc(k)}" class="accent-violet-500"> ${esc(v)}</label>`).join('')}</div></fieldset>
        <div><p class="mb-1.5 text-sm font-medium text-gray-300">How bad are the problems?</p>${choices('impact', opts.survey.impact, 'none')}</div>
      </section>

      <section data-step="performance" hidden>${choices('performance', opts.survey.performance, 'smooth')}</section>

      <section data-step="system" hidden class="grid gap-3 sm:grid-cols-2">
        ${SYSTEM_FIELDS.map(([k, t]) => label(t, `<input name="sys_${k}" class="field text-xs" value="${esc(String(d.system[k] ?? ''))}">`)).join('')}
        ${label('CPU vendor', `<select name="sys_cpuVendor" class="field">${options(Object.fromEntries(Object.values(sys.cpuVendors).map((v) => [v, v])), d.system.cpuVendor, 'Unknown')}</select>`)}
        ${label('GPU vendor', `<select name="sys_gpuVendor" class="field">${options(Object.fromEntries(Object.values(sys.gpuVendors).map((v) => [v, v])), d.system.gpuVendor, 'Unknown')}</select>`)}
        ${label('Architecture', `<select name="sys_architecture" class="field">${options(sys.architectures, d.system.architecture, 'Unknown')}</select>`)}
        ${label('Display server', `<select name="sys_displayServer" class="field">${options(sys.displayServers, d.system.displayServer, 'Unknown')}</select>`)}
        ${label('RAM (GB)', `<input name="sys_ramGb" type="number" min="1" class="field text-xs" value="${d.system.ramGb || ''}">`)}
      </section>

      <section data-step="result" hidden class="space-y-4">
        ${label('Rating <span class="text-xs text-gray-500">(suggested from your answers, adjustable by one tier)</span>', '<select name="rating" class="field"></select>')}
        ${label('Notes', '<textarea name="notes" rows="5" maxlength="5000" class="field" placeholder="What worked, what did not, any fixes…"></textarea>')}
      </section>

      <div class="flex items-center justify-between gap-3"><span data-error class="min-w-0 flex-1 text-sm text-red-400"></span>
        <button type="button" class="btn btn-ghost" data-back>Back</button>
        <button type="button" class="btn btn-primary" data-next>Next</button>
        <button type="submit" class="btn btn-primary" data-submit hidden>Submit report</button></div>
    </form>`;
  document.body.append(dialog);
  makeDraggable(dialog);

  const form = dialog.querySelector('form')!;
  const el = <T extends HTMLElement>(sel: string) => form.querySelector<T>(sel)!;
  const field = (name: string) => form.elements.namedItem(name) as HTMLInputElement | HTMLSelectElement;
  const get = (name: string) => field(name).value;
  const survey = (): Survey => ({
    starts: get('starts'), tweaks: get('tweaks'), impact: get('impact'), performance: get('performance'),
    issues: [...form.querySelectorAll<HTMLInputElement>('[name=issues]:checked')].map((c) => c.value),
  });

  const native = () => get('launcher') === 'native';
  const runnerName = () => (get('runnerPick') === OTHER ? get('runnerName') : get('runnerPick')).trim();
  const runnerVersion = () => (get('versionPick') === OTHER || !get('versionPick') ? get('runnerVersion') : get('versionPick')).trim();

  const syncRunner = () => {
    form.querySelectorAll<HTMLElement>('[data-runner]').forEach((e) => (e.hidden = native()));
    const pick = get('runnerPick');
    field('runnerName').classList.toggle('hidden', pick !== OTHER);
    const known = opts.runners.find((r) => r.name === pick);
    const versionPick = field('versionPick') as HTMLSelectElement;
    if (versionPick.dataset.for !== pick) {
      versionPick.dataset.for = pick;
      versionPick.innerHTML = `<option value="">Choose a version…</option>${(known?.versions ?? []).map((v) => `<option value="${esc(v)}">${esc(v)}</option>`).join('')}<option value="${OTHER}">Other…</option>`;
      field('runnerVersion').value = '';
    }
    field('runnerVersion').classList.toggle('hidden', get('versionPick') !== OTHER);
  };

  const refreshRating = () => {
    const at = RATINGS.indexOf(suggest(survey()));
    const rating = field('rating') as HTMLSelectElement;
    const keep = rating.value;
    const list = RATINGS.slice(Math.max(0, at - 1), at + 2);
    rating.innerHTML = [...list].reverse().map((r) => `<option value="${r}" ${r === (list.includes(keep as Rating) ? keep : RATINGS[at]) ? 'selected' : ''}>${RATING_LABELS[r]}</option>`).join('');
  };

  const order = ['setup', 'starts', 'tweaks', 'performance', 'system', 'result'];
  const active = () => order.filter((s) => get('starts') === 'yes' || (s !== 'tweaks' && s !== 'performance'));
  let index = 0;
  const show = () => {
    const list = active();
    index = Math.min(index, list.length - 1);
    form.querySelectorAll<HTMLElement>('[data-step]').forEach((s) => (s.hidden = s.dataset.step !== list[index]));
    el('[data-step-name]').textContent = steps[order.indexOf(list[index])];
    el('[data-step-count]').textContent = `${index + 1} / ${list.length}`;
    el<HTMLElement>('[data-bar]').style.width = `${((index + 1) / list.length) * 100}%`;
    el<HTMLButtonElement>('[data-back]').style.visibility = index === 0 ? 'hidden' : 'visible';
    const last = index === list.length - 1;
    el<HTMLElement>('[data-next]').hidden = last;
    el<HTMLElement>('[data-submit]').hidden = !last;
    el('[data-error]').textContent = '';
    if (list[index] === 'result') refreshRating();
  };

  const problem = (): string => {
    const step = active()[index];
    if (step === 'setup' && !native() && (!runnerName() || !runnerVersion())) return 'Choose the runner and its version.';
    return '';
  };

  form.addEventListener('change', () => {
    syncRunner();
    if (active()[index] === 'starts') show();
  });
  form.addEventListener('click', (e) => {
    const t = e.target as HTMLElement;
    const chip = t.closest<HTMLElement>('[data-mine]')?.dataset.mine;
    if (chip) {
      const known = opts.runners.find((r) => chip.toLowerCase().startsWith(r.name.toLowerCase()));
      (field('runnerPick') as HTMLSelectElement).value = known ? known.name : OTHER;
      syncRunner();
      if (known) {
        const rest = chip.slice(known.name.length).replace(/^[\s_-]+/, '');
        const hit = known.versions.find((v) => v === rest);
        (field('versionPick') as HTMLSelectElement).value = hit ?? OTHER;
        field('runnerVersion').value = rest;
      } else {
        field('runnerName').value = chip;
        (field('versionPick') as HTMLSelectElement).value = OTHER;
      }
      syncRunner();
    }
    if (t.closest('[data-next]')) {
      const msg = problem();
      if (msg) el('[data-error]').textContent = msg;
      else {
        index++;
        show();
      }
    }
    if (t.closest('[data-back]')) {
      index--;
      show();
    }
  });
  syncRunner();
  show();

  const close = () => {
    dialog.close();
    dialog.remove();
  };
  dialog.addEventListener('click', (e) => {
    if ((e.target as HTMLElement).closest('[data-close]') || e.target === dialog) close();
  });
  dialog.addEventListener('cancel', () => dialog.remove());

  form.addEventListener('submit', async (e) => {
    e.preventDefault();
    const submit = el<HTMLButtonElement>('[data-submit]');
    const error = el('[data-error]');
    error.textContent = '';
    submit.disabled = true;
    const system: Record<string, unknown> = { ramGb: get('sys_ramGb') };
    for (const k of [...SYSTEM_FIELDS.map(([f]) => f), 'cpuVendor', 'gpuVendor', 'architecture', 'displayServer']) system[k] = get(`sys_${k}`);
    const answers = survey();
    try {
      await reports.submit(d.slug, {
        launcher: get('launcher'),
        runnerName: native() ? '' : runnerName(),
        runnerVersion: native() ? '' : runnerVersion(),
        rating: get('rating'),
        survey: answers.starts === 'no' ? { starts: 'no' } : answers,
        launchArgs: get('launchArgs') || undefined,
        notes: get('notes') || undefined,
        system,
      });
      toast('Report submitted. Thank you!');
      close();
    } catch (err) {
      error.textContent = String(err);
      submit.disabled = false;
    }
  });

  dialog.showModal();
};
