<script>
  // Thumbnail of an EleLa picture (foto.ID). Hover or keyboard focus shows a larger
  // preview next to it, click opens the full picture. Missing pictures (no blob,
  // only a file path) hide themselves.
  import Modal from './Modal.svelte';
  import { photoUrl } from '../lib/api.js';
  import { t } from '../lib/i18n.svelte.js';

  let { id, size = 28, preview = 300, alt = '', caption = '' } = $props();
  let broken = $state(false);
  let pop = $state(null); // {left, top} while the preview is shown
  let open = $state(false);
  let el;

  const src = $derived(photoUrl(id));

  function show() {
    if (broken || !el) return;
    const r = el.getBoundingClientRect();
    const gap = 10;
    // Right of the thumbnail if there is room, otherwise left; keep inside the viewport.
    let left = r.right + gap;
    if (left + preview > window.innerWidth - 8) left = Math.max(8, r.left - gap - preview);
    let top = Math.min(Math.max(8, r.top + r.height / 2 - preview / 2), window.innerHeight - preview - 8);
    pop = { left, top };
  }
  const hide = () => (pop = null);
  function zoom(e) {
    e.stopPropagation();
    e.preventDefault();
    pop = null;
    open = true;
  }
</script>

{#if id && !broken}
  <button
    bind:this={el}
    class="thumb"
    style:width={`${size}px`}
    style:height={`${size}px`}
    onmouseenter={show}
    onmouseleave={hide}
    onfocus={show}
    onblur={hide}
    onclick={zoom}
    aria-label={t('photo.open', { name: alt || caption })}
  >
    <img {src} alt={alt} loading="lazy" onerror={() => (broken = true)} />
  </button>
  {#if pop}
    <div class="pop" style:left={`${pop.left}px`} style:top={`${pop.top}px`} style:width={`${preview}px`} style:height={`${preview}px`} aria-hidden="true">
      <img {src} alt="" />
      {#if caption || alt}<span class="cap">{caption || alt}</span>{/if}
    </div>
  {/if}
  {#if open}
    <Modal bind:open title={caption || alt || t('photo.title')} width={900}>
      <img class="full" {src} alt={alt} />
    </Modal>
  {/if}
{/if}

<style>
  .thumb {
    padding: 0; border: 1px solid var(--line); border-radius: 3px; background: #fff;
    cursor: zoom-in; flex: none; display: inline-grid; place-items: center; overflow: hidden; vertical-align: middle;
  }
  .thumb:hover { border-color: var(--copper); }
  .thumb img { width: 100%; height: 100%; object-fit: contain; }
  .pop {
    position: fixed; z-index: 60; pointer-events: none;
    background: #fff; border: 1px solid var(--line-2); border-radius: var(--r-m);
    box-shadow: 0 8px 28px rgba(15, 79, 70, 0.28);
    display: grid; grid-template-rows: 1fr auto; padding: var(--s2);
  }
  .pop img { width: 100%; height: 100%; object-fit: contain; min-height: 0; }
  .cap { font-size: 0.8rem; color: var(--ink-2); padding-top: var(--s1); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .full { width: 100%; max-height: 78vh; object-fit: contain; background: #fff; }
  @media (prefers-reduced-motion: no-preference) {
    .pop { animation: pop-in 0.12s ease-out; }
    @keyframes pop-in { from { opacity: 0; transform: scale(0.96); } }
  }
</style>
