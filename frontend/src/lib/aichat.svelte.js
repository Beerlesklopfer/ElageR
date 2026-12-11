// SPDX-FileCopyrightText: 2026 ElageR contributors
// SPDX-License-Identifier: AGPL-3.0-only

// The AI chat of the camera window: the conversation stays in this tab (closing the
// window keeps it, "new conversation" clears it); ElageR asks the model on the server.
import { api } from './api.js';

export const chat = $state({
  /** [{role: 'user'|'assistant', content, pics: [objectURL], steps, putaway, question, error}] */
  messages: [],
  busy: false,
  endpoints: [],
  endpoint: '',
  loaded: false,
  /** the list of endpoints could not be loaded (not the same as "none set up") */
  loadError: '',
  /** text put into the input from outside (code reading: "ask the AI"), taken by the chat */
  draft: '',
  draftN: 0,
});

/** Puts `text` into the chat's input (the user still sends it). */
export function prefill(text) {
  chat.draft = text;
  chat.draftN++;
}
// the pictures of the latest user message as data URLs (outside the state, large)
let lastImages = [];

export async function loadEndpoints() {
  chat.loadError = '';
  try {
    chat.endpoints = await api.get('/ai/endpoints');
    if (!chat.endpoints.some((e) => e.name === chat.endpoint)) chat.endpoint = chat.endpoints[0]?.name ?? '';
  } catch (e) { chat.endpoints = []; chat.loadError = e.message || String(e); }
  chat.loaded = true;
}

export function resetChat() {
  if (chat.busy) return;
  for (const m of chat.messages) for (const u of m.pics ?? []) URL.revokeObjectURL(u);
  chat.messages = [];
  lastImages = [];
}

const toDataUrl = (blob) => new Promise((ok, bad) => {
  const r = new FileReader();
  r.onload = () => ok(r.result);
  r.onerror = () => bad(r.error);
  r.readAsDataURL(blob);
});

/** Sends a question with the pictures `blobs` (may be empty); the answer is appended. */
export async function send(text, blobs = []) {
  if (chat.busy) return;
  chat.busy = true;
  let last = -1;
  try {
    lastImages = await Promise.all(blobs.map(toDataUrl));
    chat.messages.push({ role: 'user', content: text, pics: blobs.map((b) => URL.createObjectURL(b)) });
    last = chat.messages.length - 1;
    // earlier pictures stay out (the model only looks at the latest ones)
    const messages = chat.messages
      .filter((m) => !m.error)
      .map((m, i, all) => ({ role: m.role, content: m.content, images: i === all.length - 1 && m.role === 'user' ? lastImages : [] }));
    const r = await api.post('/ai/chat', { endpoint: chat.endpoint || null, messages });
    chat.messages.push({ role: 'assistant', content: r.reply, steps: r.steps, putaway: r.putaway, question: r.question, model: r.model });
  } catch (e) {
    chat.messages.push({ role: 'assistant', content: e.message, error: true, about: last });
  } finally {
    chat.busy = false;
  }
}
