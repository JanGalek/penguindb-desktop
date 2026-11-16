/** Replaces native select popups and number spinners with styled controls; the native elements stay in the DOM as the source of truth. */

let open: { close: () => void } | null = null;

const dispatch = (el: HTMLElement): void => {
  el.dispatchEvent(new Event('input', { bubbles: true }));
  el.dispatchEvent(new Event('change', { bubbles: true }));
};

const enhanceSelect = (select: HTMLSelectElement): void => {
  select.dataset.enh = '1';
  select.style.display = 'none';
  const button = document.createElement('button');
  button.type = 'button';
  button.className = `${select.className} dd`;
  button.setAttribute('aria-haspopup', 'listbox');
  select.before(button);

  const label = (): string => select.selectedOptions[0]?.textContent?.trim() || '—';
  const sync = (): void => {
    button.disabled = select.disabled;
    const text = label();
    const dim = !select.value;
    button.innerHTML = `<span class="truncate${dim ? ' text-gray-500' : ''}"></span>`;
    button.firstElementChild!.textContent = text;
  };
  sync();
  new MutationObserver(sync).observe(select, { childList: true, subtree: true, attributes: true });
  select.addEventListener('change', sync);
  button.addEventListener('pointerenter', sync);

  button.addEventListener('click', (e) => {
    e.preventDefault();
    if (open) {
      const wasMine = menuOwner === button;
      open.close();
      if (wasMine) return;
    }
    sync();
    showMenu(select, button, sync);
  });
};

let menuOwner: HTMLElement | null = null;

const showMenu = (select: HTMLSelectElement, button: HTMLButtonElement, sync: () => void): void => {
  const menu = document.createElement('div');
  menu.className = 'dd-menu';
  menu.setAttribute('role', 'listbox');
  const items = [...select.options].map((option, index) => {
    const item = document.createElement('button');
    item.type = 'button';
    item.className = 'dd-item';
    item.disabled = option.disabled;
    item.setAttribute('role', 'option');
    item.dataset.index = String(index);
    item.textContent = option.textContent?.trim() || '—';
    if (option.selected) item.classList.add('is-selected');
    return item;
  });
  menu.append(...items);
  (button.closest('dialog[open]') ?? document.body).append(menu);

  const rect = button.getBoundingClientRect();
  const below = window.innerHeight - rect.bottom;
  menu.style.minWidth = `${rect.width}px`;
  menu.style.left = `${Math.min(rect.left, window.innerWidth - menu.offsetWidth - 8)}px`;
  const height = Math.min(menu.scrollHeight, 288);
  if (below < height + 12 && rect.top > below) {
    menu.style.maxHeight = `${Math.min(288, rect.top - 12)}px`;
    menu.style.top = `${rect.top - Math.min(height, rect.top - 12) - 6}px`;
  } else {
    menu.style.maxHeight = `${Math.min(288, below - 12)}px`;
    menu.style.top = `${rect.bottom + 6}px`;
  }
  menu.querySelector<HTMLElement>('.is-selected')?.scrollIntoView({ block: 'nearest' });

  let active = Math.max(0, select.selectedIndex);
  const mark = (): void => items.forEach((it, i) => it.classList.toggle('is-active', i === active));
  mark();

  const close = (): void => {
    menu.remove();
    document.removeEventListener('pointerdown', outside, true);
    document.removeEventListener('keydown', keys, true);
    window.removeEventListener('resize', close);
    document.removeEventListener('scroll', onScroll, true);
    open = null;
    menuOwner = null;
  };
  const choose = (index: number): void => {
    if (select.options[index] && !select.options[index].disabled) {
      select.selectedIndex = index;
      sync();
      dispatch(select);
    }
    close();
    button.focus();
  };
  const onScroll = (e: Event): void => {
    if (!menu.contains(e.target as Node)) close();
  };
  const outside = (e: Event): void => {
    if (!menu.contains(e.target as Node) && !button.contains(e.target as Node)) close();
  };
  const keys = (e: KeyboardEvent): void => {
    if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); close(); button.focus(); return; }
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      const step = e.key === 'ArrowDown' ? 1 : -1;
      do active = (active + step + items.length) % items.length; while (items[active].disabled && items.some((i) => !i.disabled));
      mark();
      items[active].scrollIntoView({ block: 'nearest' });
    } else if (e.key === 'Enter' || e.key === ' ') {
      e.preventDefault();
      choose(active);
    }
  };
  menu.addEventListener('click', (e) => {
    const item = (e.target as HTMLElement).closest<HTMLElement>('.dd-item');
    if (item) choose(Number(item.dataset.index));
  });
  menu.addEventListener('pointermove', (e) => {
    const item = (e.target as HTMLElement).closest<HTMLElement>('.dd-item');
    if (item && Number(item.dataset.index) !== active) { active = Number(item.dataset.index); mark(); }
  });
  document.addEventListener('pointerdown', outside, true);
  document.addEventListener('keydown', keys, true);
  window.addEventListener('resize', close);
  document.addEventListener('scroll', onScroll, true);
  open = { close };
  menuOwner = button;
};

const enhanceNumber = (input: HTMLInputElement): void => {
  input.dataset.enh = '1';
  const wrap = document.createElement('div');
  wrap.className = 'num-wrap';
  input.replaceWith(wrap);
  const stepper = document.createElement('div');
  stepper.className = 'num-steps';
  stepper.innerHTML = '<button type="button" tabindex="-1" data-dir="1" aria-label="Increase"><svg viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="m5 12 5-5 5 5"/></svg></button><button type="button" tabindex="-1" data-dir="-1" aria-label="Decrease"><svg viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="m5 8 5 5 5-5"/></svg></button>';
  wrap.append(input, stepper);
  stepper.addEventListener('click', (e) => {
    const dir = (e.target as HTMLElement).closest<HTMLElement>('[data-dir]')?.dataset.dir;
    if (!dir || input.disabled) return;
    if (!input.value) input.value = input.min || '0';
    else if (dir === '1') input.stepUp();
    else input.stepDown();
    dispatch(input);
  });
};

const scan = (root: ParentNode): void => {
  root.querySelectorAll<HTMLSelectElement>('select.field:not([data-enh]):not([multiple])').forEach(enhanceSelect);
  root.querySelectorAll<HTMLInputElement>('input[type="number"].field:not([data-enh])').forEach(enhanceNumber);
};

export const installControls = (): void => {
  scan(document);
  let queued = false;
  new MutationObserver(() => {
    if (queued) return;
    queued = true;
    queueMicrotask(() => {
      queued = false;
      scan(document);
    });
  }).observe(document.body, { childList: true, subtree: true });
};
