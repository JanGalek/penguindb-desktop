const KEY = 'penguindb.log';
const MAX = 150;

let lines: string[] = [];
try {
  lines = JSON.parse(localStorage.getItem(KEY) ?? '[]') as string[];
} catch {
  lines = [];
}

const save = () => {
  try {
    localStorage.setItem(KEY, JSON.stringify(lines.slice(-MAX)));
  } catch {
    /* storage full or unavailable */
  }
};

export const log = (level: string, ...parts: unknown[]): void => {
  const text = parts.map((p) => (p instanceof Error ? `${p.message}` : typeof p === 'string' ? p : JSON.stringify(p))).join(' ');
  lines.push(`${new Date().toISOString()} ${level} ${text.slice(0, 400)}`);
  if (lines.length > MAX) lines = lines.slice(-MAX);
  save();
};

/** Records uncaught errors and console.error/warn output so they can be attached to a report. */
export const installLog = (): void => {
  for (const level of ['error', 'warn'] as const) {
    const original = console[level].bind(console);
    console[level] = (...args: unknown[]) => {
      log(level, ...args);
      original(...args);
    };
  }
  window.addEventListener('error', (e) => log('error', e.message));
  window.addEventListener('unhandledrejection', (e) => log('error', 'unhandled', e.reason));
};

export const tail = (chars: number): string => {
  const out: string[] = [];
  let size = 0;
  for (const l of [...lines].reverse()) {
    size += l.length + 1;
    if (size > chars) break;
    out.unshift(l);
  }
  return out.join('\n');
};
