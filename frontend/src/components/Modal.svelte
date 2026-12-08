<!-- SPDX-FileCopyrightText: 2026 ElageR contributors -->
<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script>
  // Native <dialog>: focus trap, Esc and backdrop come for free.
  let { title, open = $bindable(false), width = 480, children, actions } = $props();
  let dlg;
  $effect(() => {
    if (!dlg) return;
    if (open && !dlg.open) {
      dlg.showModal();
      // start in the first text field instead of on the close button; an [autofocus] field wins.
      // Never a checkbox or file input (Space/Enter would toggle or open them), and not on
      // touch screens, where focusing pops up the keyboard.
      if (!matchMedia('(pointer: coarse)').matches) {
        const text = ':is(input:not([type]), input[type=text], input[type=search], input[type=number], input[type=email], input[type=url], input[type=tel], textarea, select):not([disabled])';
        (dlg.querySelector('.body [autofocus]') ?? dlg.querySelector(`.body ${text}`))?.focus();
      }
    }
    if (!open && dlg.open) dlg.close();
  });
</script>

<dialog bind:this={dlg} onclose={() => (open = false)} style:width={`min(${width}px, 94vw)`}>
  <header><h2>{title}</h2><button type="button" class="btn quiet small" onclick={() => (open = false)} aria-label="Close">✕</button></header>
  <div class="body">{@render children?.()}</div>
  {#if actions}<footer>{@render actions()}</footer>{/if}
</dialog>

<style>
  dialog { border: 1px solid var(--line-2); border-radius: var(--r-m); padding: 0; background: var(--silk); color: var(--ink); }
  dialog::backdrop { background: rgba(11, 61, 54, 0.35); }
  header { display: flex; justify-content: space-between; align-items: center; padding: var(--s4) var(--s5) var(--s2); }
  .body { padding: var(--s2) var(--s5) var(--s4); display: grid; gap: var(--s3); }
  footer { display: flex; justify-content: flex-end; gap: var(--s2); padding: var(--s3) var(--s5) var(--s4); border-top: 1px solid var(--line); }
</style>
