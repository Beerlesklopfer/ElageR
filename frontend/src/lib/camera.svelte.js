// SPDX-FileCopyrightText: 2026 ElageR contributors
// SPDX-License-Identifier: AGPL-3.0-only
// Cameras of this workstation, shared with the AI (camera_snapshot): the user picks
// the cameras in the camera popup (header button); their streams stay open in hidden video elements so
// a picture can be taken on whatever page the tab shows. Browsers allow cameras only
// in a secure context (https:// or localhost).

import { t } from './i18n.svelte.js';
import { session } from './session.svelte.js';

const KEY = 'elager.cameras';
/** the Claude API takes at most 5 MB of base64 per picture: 3.75 MB raw (server limit, too) */
const MAX_BYTES = (5 * 1024 * 1024 / 4) * 3;

export const camera = $state({
  /** available video inputs: {id, label} */
  devices: [],
  /** device ids the user switched on (remembered in this browser) */
  chosen: loadChosen(),
  /** device ids with a running stream */
  live: [],
  /** the browser revealed the names (the user allowed a camera once) */
  named: false,
  error: '',
  supported: typeof navigator !== 'undefined' && !!navigator.mediaDevices?.getUserMedia,
  secure: typeof window !== 'undefined' && window.isSecureContext,
});

/** device id → {stream, video} */
const streams = new Map();
/** device id → pending open (one getUserMedia per camera at a time) */
const opening = new Map();
/** cameras allowed at all (remote control on); a stream that arrives after switching off is stopped */
let enabled = false;
/** cameras the user (or the remembered choice) wants on; an open that was given up is stopped */
const wanted = new Set();
let onChange = () => {};

function loadChosen() {
  try {
    const v = JSON.parse(localStorage.getItem(KEY) || '[]');
    return Array.isArray(v) ? v.filter((x) => typeof x === 'string').slice(0, 4) : [];
  } catch { return []; }
}

function saveChosen() {
  localStorage.setItem(KEY, JSON.stringify(camera.chosen));
}

/** Called after cameras went on or off (the remote control reports them). */
export function onCameraChange(fn) { onChange = fn; }

/** Names of the running cameras, in the order the AI addresses them. */
export function cameraNames() {
  return camera.live.map((id, i) => camera.devices.find((d) => d.id === id)?.label || t('camera.fallback', { n: i + 1 }));
}

/** The stream of a running camera (for the preview in the camera popup). */
export function cameraStream(id) { return streams.get(id)?.stream ?? null; }

/** Lists the cameras; their names are known only once the user allowed one. */
export async function refreshDevices() {
  if (!camera.supported) return;
  try {
    const all = await navigator.mediaDevices.enumerateDevices();
    const vids = all.filter((d) => d.kind === 'videoinput');
    camera.named = vids.some((d) => d.label);
    camera.devices = vids.map((d, i) => ({ id: d.deviceId, label: d.label || t('camera.fallback', { n: i + 1 }) }));
  } catch (e) { camera.error = String(e?.message || e); }
}

function open(id) {
  if (streams.has(id)) return Promise.resolve();
  if (!opening.has(id)) opening.set(id, start(id).finally(() => opening.delete(id)));
  return opening.get(id);
}

async function start(id) {
  const stream = await navigator.mediaDevices.getUserMedia({
    video: { deviceId: id ? { exact: id } : undefined, width: { ideal: 1920 }, height: { ideal: 1080 } },
    audio: false,
  });
  const video = document.createElement('video');
  video.muted = true;
  video.playsInline = true;
  video.srcObject = stream;
  await video.play().catch(() => {});
  // switched off meanwhile (remote control off): do not keep the camera running
  if (!enabled || !wanted.has(id)) {
    stream.getTracks().forEach((tr) => tr.stop());
    video.srcObject = null;
    // unticked while starting: no message; switched off: say why
    throw enabled ? Object.assign(new Error('abgebrochen'), { name: 'AbortError' }) : new Error(t('camera.needs_remote'));
  }
  // the camera unplugged: forget the stream
  stream.getVideoTracks()[0]?.addEventListener('ended', () => close(id, true));
  streams.set(id, { stream, video });
}

function close(id, report = false) {
  const s = streams.get(id);
  if (!s) return;
  s.stream.getTracks().forEach((t) => t.stop());
  s.video.srcObject = null;
  streams.delete(id);
  if (report) { sync(); onChange(); }
}

function sync() {
  camera.live = camera.chosen.filter((id) => streams.has(id));
}

/** Switches camera `id` on or off and remembers the choice. */
export async function toggleCamera(id, on) {
  camera.error = '';
  // remote control just switched on (its start is debounced): cameras are allowed already
  if (on && !enabled && session.remote) enabled = true;
  if (on && !enabled) { camera.error = t('camera.needs_remote'); return; }
  if (on) {
    wanted.add(id);
    try {
      await open(id);
      if (!camera.chosen.includes(id)) camera.chosen = [...camera.chosen, id].slice(0, 4);
    } catch (e) { if (e?.name !== 'AbortError') { wanted.delete(id); camera.error = errorText(e); } }
  } else {
    wanted.delete(id);
    close(id);
    camera.chosen = camera.chosen.filter((x) => x !== id);
  }
  saveChosen();
  sync();
  onChange();
}

/** First use: asks for permission once so the browser reveals the camera names. */
export async function askPermission() {
  camera.error = '';
  try {
    const s = await navigator.mediaDevices.getUserMedia({ video: true, audio: false });
    s.getTracks().forEach((t) => t.stop());
  } catch (e) { camera.error = errorText(e); }
  await refreshDevices();
}

/** Opens the remembered cameras again, without asking (only if already allowed). */
export async function resumeCameras() {
  enabled = true;
  if (!camera.supported || !camera.secure || !camera.chosen.length) return;
  try {
    const p = await navigator.permissions?.query({ name: 'camera' });
    if (p && p.state !== 'granted') return;
  } catch { /* no permissions API: try anyway */ }
  await refreshDevices();
  for (const id of camera.chosen) {
    if (enabled && camera.devices.some((d) => d.id === id)) {
      wanted.add(id);
      try { await open(id); } catch { /* busy or gone: stays off */ }
    }
  }
  sync();
  onChange();
}

export function stopCameras() {
  enabled = false;
  releasePictures();
  wanted.clear();
  for (const id of [...streams.keys()]) close(id);
  sync();
  onChange();
}

function errorText(e) {
  if (e?.name === 'NotAllowedError') return t('camera.err_denied');
  if (e?.name === 'NotReadableError') return t('camera.err_busy');
  if (e?.name === 'NotFoundError' || e?.name === 'OverconstrainedError') return t('camera.err_missing');
  return String(e?.message || e);
}

/**
 * Takes one JPEG per running camera (or only camera `index`), at most
 * `maxWidth` pixels wide. Returns [{id, name, blob}].
 */
export async function takePictures(index, maxWidth = 1600) {
  const ids = index == null ? camera.live : [camera.live[index]].filter(Boolean);
  if (!ids.length) throw new Error(index == null ? 'Keine Kamera eingeschaltet' : `Keine Kamera Nr. ${index}`);
  const names = cameraNames();
  const out = [];
  for (const id of ids) {
    const { video } = streams.get(id);
    if (video.readyState < 2) await new Promise((r) => { video.onloadeddata = r; setTimeout(r, 2000); });
    const w = video.videoWidth, h = video.videoHeight;
    if (!w || !h) throw new Error('Die Kamera liefert kein Bild');
    // smaller until the picture fits the 5 MB limit
    let width = Math.min(w, maxWidth), blob = null;
    for (let i = 0; i < 4; i++) {
      const canvas = document.createElement('canvas');
      canvas.width = Math.round(width);
      canvas.height = Math.round((h * width) / w);
      canvas.getContext('2d').drawImage(video, 0, 0, canvas.width, canvas.height);
      blob = await new Promise((r) => canvas.toBlob(r, 'image/jpeg', i ? 0.75 : 0.85));
      if (!blob) throw new Error('Bild konnte nicht erzeugt werden');
      if (blob.size <= MAX_BYTES) break;
      width *= 0.7;
    }
    if (blob.size > MAX_BYTES) throw new Error('Bild zu groß');
    out.push({ id, name: names[camera.live.indexOf(id)], blob });
  }
  return out;
}

/**
 * Pictures frozen for the AI (button Snapshot, or automatically when asking): camera_snapshot
 * returns these instead of live ones until they are let go. {at, auto, pics: [{id, name, url}]};
 * the blobs stay outside the state.
 */
export const held = $state({ at: '', auto: false, pics: [] });
let heldBlobs = [];
let holding = null;

/** Freezes one picture per running camera; `auto`: taken for a question, let go with its answer. */
export function holdPictures(auto = false) {
  if (!holding) {
    holding = takePictures(null, 3840)
      .then((pics) => {
        releasePictures();
        heldBlobs = pics;
        Object.assign(held, { at: new Date().toISOString(), auto, pics: pics.map((p) => ({ id: p.id, name: p.name, url: URL.createObjectURL(p.blob) })) });
      })
      .finally(() => { holding = null; });
  }
  return holding;
}

/** Lets the frozen pictures go: camera_snapshot looks live again. */
export function releasePictures() {
  for (const p of held.pics) URL.revokeObjectURL(p.url);
  heldBlobs = [];
  Object.assign(held, { at: '', auto: false, pics: [] });
}

/** The frozen pictures (or only number `index`), at most `maxWidth` wide; null if none are held. */
export async function heldPictures(index, maxWidth = 1600) {
  if (!heldBlobs.length) return null;
  const pics = index == null ? heldBlobs : [heldBlobs[index]].filter(Boolean);
  if (!pics.length) throw new Error(`Kein eingefrorenes Bild Nr. ${index}`);
  return Promise.all(pics.map(async (p) => ({ ...p, blob: await shrink(p.blob, maxWidth) })));
}

async function shrink(blob, maxWidth) {
  const img = await createImageBitmap(blob);
  try {
    if (img.width <= maxWidth) return blob;
    const canvas = document.createElement('canvas');
    canvas.width = Math.round(maxWidth);
    canvas.height = Math.round((img.height * maxWidth) / img.width);
    canvas.getContext('2d').drawImage(img, 0, 0, canvas.width, canvas.height);
    return (await new Promise((r) => canvas.toBlob(r, 'image/jpeg', 0.85))) || blob;
  } finally { img.close(); }
}
