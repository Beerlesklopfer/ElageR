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

window.addEventListener('hashchange', () => Object.assign(route, { id: null, sub: null, query: {} }, parse()));

export function go(view, id = null, query = null) {
  let h = `#/${view}`;
  if (id !== null && id !== undefined) h += `/${id}`;
  if (query) {
    const q = new URLSearchParams(query).toString();
    if (q) h += `?${q}`;
  }
  location.hash = h;
}
