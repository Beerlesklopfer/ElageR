// SPDX-FileCopyrightText: 2026 ElageR contributors
// SPDX-License-Identifier: AGPL-3.0-only
// The app's own questions instead of the browser's confirm()/prompt(): one <ConfirmHost/>
// in App.svelte shows them, callers await the answer.
//   if (!(await ask({ title, text, ok, danger: true }))) return;
//   const name = await askText({ title, label, value }); // null = cancelled
import { t } from './i18n.svelte.js';

/** The question on screen (null = none); read by ConfirmHost. */
export const question = $state({ current: null });

function open(q) {
  // a newer question replaces an older one still open: that one counts as cancelled
  question.current?.resolve(q.kind === 'text' ? null : false);
  return new Promise((resolve) => { question.current = { ...q, resolve }; });
}

/** Settles the open question with `value` (ConfirmHost). */
export function settle(value) {
  const q = question.current;
  if (!q) return;
  question.current = null;
  q.resolve(value);
}

/**
 * Yes/no question. text: what exactly happens (name the item, say whether it can be undone);
 * ok: the button labelled with the action; danger: red button, focus starts on Cancel.
 * Resolves true (ok) or false (cancel, Esc, ×).
 */
export function ask({ title, text, ok = t('common.ok'), cancel = t('common.cancel'), danger = false }) {
  return open({ kind: 'confirm', title, text, ok, cancel, danger });
}

/** Yes/no for deleting `name` for good: red "Delete" button. */
export function askDelete(name, text = t('common.confirm_delete', { name })) {
  return ask({ title: t('confirm.delete_title'), text, ok: t('common.delete'), danger: true });
}

/** Asks for a line of text; resolves the trimmed text, or null when cancelled or empty. */
export function askText({ title, label, value = '', text = '', ok = t('common.ok'), cancel = t('common.cancel') }) {
  return open({ kind: 'text', title, label, value, text, ok, cancel });
}

/**
 * A leave guard for setLeaveGuard that asks in the app's dialog instead of confirm():
 * it holds the leaving back, and when the user discards, `retry` (from the router)
 * repeats it without asking this guard again. `onDiscard` runs before that.
 */
export function leaveGuard(text, onDiscard = null) {
  return (retry) => {
    ask({ title: t('settings.leave_title'), text, ok: t('ini.discard'), danger: true }).then((yes) => {
      if (!yes) return;
      onDiscard?.();
      retry?.();
    });
    return false;
  };
}
