import { esc } from '../ui';

export interface MediaItem {
  kind: 'image' | 'video';
  url: string;
  title: string | null;
}

/** Turns a YouTube or Vimeo page URL into an embeddable one. */
export const embedUrl = (url: string): string | null => {
  const yt = url.match(/(?:youtube\.com\/(?:watch\?(?:.*&)?v=|embed\/|shorts\/)|youtu\.be\/)([\w-]{6,})/);
  if (yt) return `https://www.youtube-nocookie.com/embed/${yt[1]}?autoplay=1&rel=0`;
  const vi = url.match(/vimeo\.com\/(?:video\/)?(\d+)/);
  return vi ? `https://player.vimeo.com/video/${vi[1]}?autoplay=1` : null;
};

/** Shows images and videos in a modal viewer inside the app, with previous/next navigation. */
export const openLightbox = (items: MediaItem[], start: number): void => {
  let i = start;
  const dialog = document.createElement('dialog');
  dialog.className = 'lightbox';
  const render = () => {
    const m = items[i];
    const embed = m.kind === 'video' ? embedUrl(m.url) : null;
    const body = m.kind === 'image'
      ? `<img src="${esc(m.url)}" alt="" referrerpolicy="no-referrer" class="max-h-[78vh] max-w-full rounded-xl object-contain">`
      : embed
        ? `<iframe src="${esc(embed)}" allow="autoplay; fullscreen; encrypted-media" allowfullscreen class="aspect-video w-[min(88vw,1100px)] rounded-xl border-0 bg-black"></iframe>`
        : '<p class="text-sm text-gray-400">This video cannot be played inside the app.</p>';
    dialog.innerHTML = `<div class="flex flex-col items-center gap-3">
      <div class="flex w-full items-center justify-between gap-3 text-sm text-gray-300">
        <span class="truncate">${esc(m.title ?? '')} <span class="text-gray-500">${i + 1} / ${items.length}</span></span>
        <button class="btn btn-ghost btn-sm" data-close>✕ Close</button></div>
      <div class="flex items-center gap-3">
        <button class="btn btn-ghost" data-step="-1" ${items.length < 2 ? 'hidden' : ''}>‹</button>${body}
        <button class="btn btn-ghost" data-step="1" ${items.length < 2 ? 'hidden' : ''}>›</button></div></div>`;
  };
  const step = (d: number) => {
    i = (i + d + items.length) % items.length;
    render();
  };
  dialog.addEventListener('click', (e) => {
    const t = e.target as HTMLElement;
    if (t === dialog || t.closest('[data-close]')) dialog.close();
    const s = t.closest<HTMLElement>('[data-step]');
    if (s) step(Number(s.dataset.step));
  });
  dialog.addEventListener('keydown', (e) => {
    if (e.key === 'ArrowLeft') step(-1);
    if (e.key === 'ArrowRight') step(1);
  });
  dialog.addEventListener('close', () => dialog.remove());
  render();
  document.body.append(dialog);
  dialog.showModal();
};
