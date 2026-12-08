// SPDX-FileCopyrightText: 2026 ElageR contributors
// SPDX-License-Identifier: AGPL-3.0-only
// Minimal hash router: #/parts/195 → { view: 'parts', id: '195', query }.
function parse() {
  const raw = location.hash.replace(/^#\/?/, '');
  const [path, query = ''] = raw.split('?');
  const [view = 'overview', id = null, sub = null] = path.split('/').filter(Boolean);
  return { view, id, sub, query: Object.fromEntries(new URLSearchParams(query)) };
}

export const route = $state(parse());

// A page with unsaved input can veto leaving it (menu, links, search, back button).
let leaveGuard = null;
let current = location.hash;

/** Registers `fn` (returns true = may leave); returns the function that removes it again. */
export function setLeaveGuard(fn) {
  leaveGuard = fn;
  return () => { if (leaveGuard === fn) leaveGuard = null; };
}

/** True if a page holds unsaved input (asks nobody). */
export function hasUnsaved() {
  return !!leaveGuard;
}

/** True if nothing unsaved holds the user back (asks if something does). */
export function mayLeave() {
  return !leaveGuard || leaveGuard();
}

window.addEventListener('hashchange', () => {
  if (location.hash !== current && leaveGuard && !leaveGuard()) {
    // stay: put the old address back without another hashchange
    history.replaceState(null, '', current || location.pathname + location.search);
    return;
  }
  current = location.hash;
  Object.assign(route, { id: null, sub: null, query: {} }, parse());
});

/** Changes the address without a new history entry or hashchange (keeps the leave guard's view in step). */
export function replaceHash(h) {
  history.replaceState(null, '', h);
  current = location.hash;
}

export function go(view, id = null, query = null) {
  let h = `#/${view}`;
  if (id !== null && id !== undefined) h += `/${id}`;
  if (query) {
    const q = new URLSearchParams(query).toString();
    if (q) h += `?${q}`;
  }
  location.hash = h;
}
