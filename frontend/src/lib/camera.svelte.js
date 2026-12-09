// SPDX-FileCopyrightText: 2026 ElageR contributors
// SPDX-License-Identifier: AGPL-3.0-only
// Cameras of this workstation, shared with the AI (camera_snapshot): the user picks
// the cameras in the settings; their streams stay open in hidden video elements so
// a picture can be taken on whatever page the tab shows. Browsers allow cameras only
// in a secure context (https:// or localhost).

const KEY = 'elager.cameras';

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
  return camera.live.map((id, i) => camera.devices.find((d) => d.id === id)?.label || `Kamera ${i + 1}`);
}

/** The video element of a running camera (for the preview in the settings). */
export function cameraStream(id) { return streams.get(id)?.stream ?? null; }

/** Lists the cameras; their names are known only once the user allowed one. */
export async function refreshDevices() {
  if (!camera.supported) return;
  try {
    const all = await navigator.mediaDevices.enumerateDevices();
    const vids = all.filter((d) => d.kind === 'videoinput');
    camera.named = vids.some((d) => d.label);
    camera.devices = vids.map((d, i) => ({ id: d.deviceId, label: d.label || `Kamera ${i + 1}` }));
  } catch (e) { camera.error = String(e?.message || e); }
}

async function open(id) {
  if (streams.has(id)) return;
  const stream = await navigator.mediaDevices.getUserMedia({
    video: { deviceId: id ? { exact: id } : undefined, width: { ideal: 1920 }, height: { ideal: 1080 } },
    audio: false,
  });
  const video = document.createElement('video');
  video.muted = true;
  video.playsInline = true;
  video.srcObject = stream;
  await video.play().catch(() => {});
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
  if (on) {
    try {
      await open(id);
      if (!camera.chosen.includes(id)) camera.chosen = [...camera.chosen, id].slice(0, 4);
    } catch (e) { camera.error = errorText(e); }
  } else {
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
  if (!camera.supported || !camera.secure || !camera.chosen.length) return;
  try {
    const p = await navigator.permissions?.query({ name: 'camera' });
    if (p && p.state !== 'granted') return;
  } catch { /* no permissions API: try anyway */ }
  await refreshDevices();
  for (const id of camera.chosen) {
    if (camera.devices.some((d) => d.id === id)) {
      try { await open(id); } catch { /* busy or gone: stays off */ }
    }
  }
  sync();
  onChange();
}

export function stopCameras() {
  for (const id of [...streams.keys()]) close(id);
  sync();
  onChange();
}

function errorText(e) {
  if (e?.name === 'NotAllowedError') return 'Kamerazugriff im Browser nicht erlaubt';
  if (e?.name === 'NotReadableError') return 'Kamera wird von einem anderen Programm benutzt';
  if (e?.name === 'NotFoundError' || e?.name === 'OverconstrainedError') return 'Kamera nicht gefunden';
  return String(e?.message || e);
}

/**
 * Takes one JPEG per running camera (or only camera `index`), at most
 * `maxWidth` pixels wide. Returns [{name, blob}].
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
    const scale = Math.min(1, maxWidth / w);
    const canvas = document.createElement('canvas');
    canvas.width = Math.round(w * scale);
    canvas.height = Math.round(h * scale);
    canvas.getContext('2d').drawImage(video, 0, 0, canvas.width, canvas.height);
    const blob = await new Promise((r) => canvas.toBlob(r, 'image/jpeg', 0.85));
    if (!blob) throw new Error('Bild konnte nicht erzeugt werden');
    out.push({ name: names[camera.live.indexOf(id)], blob });
  }
  return out;
}
