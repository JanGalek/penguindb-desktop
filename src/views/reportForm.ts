import { reports, SystemInfo } from '../api';
import { esc, toast } from '../ui';

const RATINGS = ['broken', 'bronze', 'silver', 'gold', 'platinum'] as const;
type Rating = (typeof RATINGS)[number];

const STARTS = { yes: 'Yes, it starts', no: 'No, it does not start' };
const TWEAKS = { none: 'No, it works out of the box', needed: 'Yes, I had to tweak something' };
const IMPACT = { none: 'No problems', minor: 'Minor problems that do not bother me', significant: 'Significant problems, but still playable', unplayable: 'Unplayable' };
const PERFORMANCE = { smooth: 'Smooth', ok: 'Good enough, with occasional stutter', poor: 'Poor' };
const ISSUES = {
  audio: 'Audio', graphics: 'Graphics glitches', input: 'Controls and controllers', performance: 'Low FPS or stutter', stability: 'Crashes or freezes',
  windowing: 'Fullscreen and resolution', video: 'Video cutscenes', saves: 'Saves and cloud sync', online: 'Multiplayer and anti-cheat', install: 'Installation or launcher',
};

interface Survey { starts: string; tweaks: string; impact: string; performance: string; issues: string[] }

/** Mirrors the server's ReportSurvey::suggest; the server validates the same rule. */
const suggest = (s: Survey): Rating => {
  if (s.starts === 'no') return 'broken';
  let rating: Rating = s.impact === 'unplayable' ? 'bronze' : s.impact === 'significant' ? 'silver' : s.impact === 'minor' ? 'gold' : s.tweaks === 'needed' ? 'gold' : 'platinum';
  if (s.performance === 'poor' && RATINGS.indexOf(rating) > RATINGS.indexOf('silver')) rating = 'silver';
  return rating;
};

const select = (name: string, options: Record<string, string>, value: string): string =>
  `<select name="${name}" class="field">${Object.entries(options).map(([k, v]) => `<option value="${k}" ${k === value ? 'selected' : ''}>${esc(v)}</option>`).join('')}</select>`;

const label = (text: string, body: string, extra = ''): string => `<label class="block space-y-1.5 ${extra}"><span class="text-sm font-medium text-gray-300">${text}</span>${body}</label>`;

const SYSTEM_FIELDS: [keyof SystemInfo, string][] = [
  ['distro', 'Distribution'], ['kernel', 'Kernel'], ['cpu', 'CPU'], ['gpuModel', 'GPU'], ['driverVersion', 'Driver'], ['desktop', 'Desktop'],
];

export interface ReportDefaults {
  slug: string;
  title: string;
  launcher: string;
  launchArgs: string;
  system: SystemInfo;
}

/** Opens a modal with the report questionnaire; resolves when it closes. */
export const openReportDialog = (d: ReportDefaults): void => {
  const dialog = document.createElement('dialog');
  dialog.className = 'report-dialog';
  dialog.innerHTML = `
    <form method="dialog" class="space-y-4 p-6">
      <header class="flex items-start justify-between gap-4"><div><h2 class="page-title !text-xl">Report compatibility</h2><p class="page-sub">${esc(d.title)} · ${esc(d.launcher)}</p></div>
        <button type="button" class="wbtn" data-close aria-label="Close">✕</button></header>
      <div class="grid gap-4 sm:grid-cols-2">
        ${d.launcher !== 'native' ? label('Runner', '<input name="runnerName" class="field" placeholder="e.g. GE-Proton">') : ''}
        ${d.launcher !== 'native' ? label('Runner version', '<input name="runnerVersion" class="field" placeholder="e.g. 10-4">') : ''}
        ${label('Does the game start?', select('starts', STARTS, 'yes'))}
        <div data-more class="contents">
          ${label('Did you have to tweak anything?', select('tweaks', TWEAKS, 'none'))}
          ${label('How bad are the problems?', select('impact', IMPACT, 'none'))}
          ${label('Performance', select('performance', PERFORMANCE, 'smooth'))}
        </div>
      </div>
      <fieldset data-more class="space-y-2"><legend class="mb-1 text-sm font-medium text-gray-300">Problems you noticed</legend>
        <div class="grid gap-x-4 gap-y-1.5 sm:grid-cols-2">${Object.entries(ISSUES).map(([k, v]) => `<label class="flex items-center gap-2 text-sm text-gray-300"><input type="checkbox" name="issues" value="${k}" class="accent-violet-500"> ${esc(v)}</label>`).join('')}</div>
      </fieldset>
      ${label('Rating <span class="text-xs text-gray-500">(suggested from your answers, adjustable by one tier)</span>', '<select name="rating" class="field capitalize"></select>')}
      ${label('Launch options', `<input name="launchArgs" class="field font-mono text-xs" maxlength="500" value="${esc(d.launchArgs)}">`)}
      ${label('Notes', '<textarea name="notes" rows="4" maxlength="5000" class="field" placeholder="What worked, what did not, any fixes…"></textarea>')}
      <details class="rounded-xl border border-white/10 p-3"><summary class="cursor-pointer text-sm font-medium text-gray-300">Detected system (editable)</summary>
        <div class="mt-3 grid gap-3 sm:grid-cols-2">${SYSTEM_FIELDS.map(([k, t]) => label(t, `<input name="sys_${k}" class="field text-xs" value="${esc(String(d.system[k] ?? ''))}">`)).join('')}</div>
      </details>
      <div class="flex items-center justify-end gap-3"><span data-error class="mr-auto text-sm text-red-400"></span>
        <button type="button" class="btn btn-ghost" data-close>Cancel</button><button type="submit" class="btn btn-primary" data-submit>Submit report</button></div>
    </form>`;
  document.body.append(dialog);

  const form = dialog.querySelector('form')!;
  const get = (name: string) => (form.elements.namedItem(name) as HTMLInputElement | HTMLSelectElement).value;
  const survey = (): Survey => ({
    starts: get('starts'), tweaks: get('tweaks'), impact: get('impact'), performance: get('performance'),
    issues: [...form.querySelectorAll<HTMLInputElement>('[name=issues]:checked')].map((c) => c.value),
  });

  const ratingSelect = form.elements.namedItem('rating') as HTMLSelectElement;
  const refresh = () => {
    const starts = get('starts') === 'yes';
    form.querySelectorAll<HTMLElement>('fieldset[data-more]').forEach((el) => (el.style.display = starts ? '' : 'none'));
    form.querySelectorAll<HTMLElement>('div[data-more]').forEach((el) => (el.style.display = starts ? 'contents' : 'none'));
    const at = RATINGS.indexOf(suggest(survey()));
    const options = RATINGS.slice(Math.max(0, at - 1), at + 2);
    ratingSelect.innerHTML = options.map((r) => `<option value="${r}" ${r === RATINGS[at] ? 'selected' : ''}>${r}</option>`).join('');
  };
  form.addEventListener('change', refresh);
  refresh();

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
    const submit = form.querySelector<HTMLButtonElement>('[data-submit]')!;
    const error = form.querySelector<HTMLElement>('[data-error]')!;
    error.textContent = '';
    submit.disabled = true;
    const system: Record<string, unknown> = {
      cpuVendor: d.system.cpuVendor, gpuVendor: d.system.gpuVendor, architecture: d.system.architecture, displayServer: d.system.displayServer, ramGb: d.system.ramGb || '',
    };
    for (const [k] of SYSTEM_FIELDS) system[k] = get(`sys_${k}`);
    const answers = survey();
    try {
      await reports.submit(d.slug, {
        launcher: d.launcher,
        runnerName: d.launcher === 'native' ? '' : get('runnerName'),
        runnerVersion: d.launcher === 'native' ? '' : get('runnerVersion'),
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
