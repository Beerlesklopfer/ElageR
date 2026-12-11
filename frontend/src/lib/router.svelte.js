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
// Guards stack: a part popup over a page with its own unsaved input adds its guard on
// top, and removing it leaves the page's guard in place. All must agree, top first.
// Scope "popup": the guard of a part window, the only one asked when that window closes.
const guards = [];
let current = location.hash;
// guards that already agreed to leave for `agreedFor` (a later guard held it back):
// asked again for the same target they would ask twice
let agreed = new Set();
let agreedFor = null;
// one change of the address that passes without asking (see leaveAnyway)
let release = null;

function ask(list, target) {
  if (agreedFor !== target) { agreed = new Set(); agreedFor = target; }
  for (const g of [...list].reverse()) {
    if (agreed.has(g)) continue;
    if (!g.fn()) return false;
    agreed.add(g);
  }
  agreed = new Set();
  agreedFor = null;
  return true;
}

/** Registers `fn` (returns true = may leave); returns the function that removes it again. */
export function setLeaveGuard(fn, scope = 'page') {
  const g = { fn, scope };
  guards.push(g);
  return () => { const i = guards.lastIndexOf(g); if (i >= 0) guards.splice(i, 1); agreed.delete(g); };
}

/** True if a page holds unsaved input (asks nobody). */
export function hasUnsaved() {
  return guards.length > 0;
}

/** True if nothing unsaved holds the user back (asks if something does). */
export function mayLeave() {
  return !guards.length || ask(guards, location.hash);
}

/** True if the part window may close (asks only its own guard, not the page's below). */
export function mayClosePopup() {
  const list = guards.filter((g) => g.scope === 'popup');
  return !list.length || ask(list, 'popup-close');
}

/** Goes to `h` without asking any guard: the user already agreed in the app's own dialog. */
export function leaveAnyway(h) {
  if (h === location.hash) return;
  release = h;
  location.hash = h;
}

window.addEventListener('hashchange', () => {
  const pass = release !== null && location.hash === release;
  release = null;
  if (!pass && location.hash !== current && guards.length && !ask(guards, location.hash)) {
    // stay: put the old address back without another hashchange
    history.replaceState(null, '', current || location.pathname + location.search);
    return;
  }
  if (pass) { agreed = new Set(); agreedFor = null; }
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
