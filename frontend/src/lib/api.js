// Thin client for the ElageR REST API. Errors carry the server's (German) message.
import { session } from './session.svelte.js';

async function request(method, path, body) {
  const headers = { 'X-ElageR-User': encodeURIComponent(session.user || '') };
  if (body !== undefined) headers['Content-Type'] = 'application/json';
  if (session.token) headers['Authorization'] = `Bearer ${session.token}`;
  const res = await fetch(`/api${path}`, {
    method,
    headers,
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  const text = await res.text();
  let data = null;
  try { data = text ? JSON.parse(text) : null; } catch { data = text; }
  if (!res.ok) {
    const err = new Error((data && data.error) || `HTTP ${res.status}`);
    err.status = res.status;
    throw err;
  }
  return data;
}

export function qs(params) {
  const p = new URLSearchParams();
  for (const [k, v] of Object.entries(params)) {
    if (v !== undefined && v !== null && v !== '' && v !== false) p.set(k, v);
  }
  const s = p.toString();
  return s ? `?${s}` : '';
}

export const api = {
  get: (p) => request('GET', p),
  post: (p, b = {}) => request('POST', p, b),
  put: (p, b = {}) => request('PUT', p, b),
  del: (p) => request('DELETE', p),
};

// <img>/<a> cannot send headers: the token goes into the query (accepted only for photos and files).
export const photoUrl = (id) =>
  id ? `/api/photos/${id}${session.token ? `?token=${encodeURIComponent(session.token)}` : ''}` : null;

// Document file (PDF, KiCad, Gerber …) by the path EleLa stores; zip = folder as ZIP.
export const fileUrl = (path, zip = false) => {
  const p = new URLSearchParams({ path });
  if (session.token) p.set('token', session.token);
  return `/api/files${zip ? '/zip' : ''}?${p}`;
};
