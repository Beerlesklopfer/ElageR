// SPDX-FileCopyrightText: 2026 ElageR contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Label layouts drawn on a canvas at the printer's resolution. The canvas width is
// the printable width across the tape (dots), its height runs along the tape. What
// the preview shows is exactly what the printer gets (1 bit, threshold 50 %).

const FONT = 'system-ui, "DejaVu Sans", "Segoe UI", Arial, sans-serif';

export const mm = (dots, dpi) => (dots * 25.4) / dpi;
export const dots = (mm_, dpi) => Math.round((mm_ * dpi) / 25.4);

/** Largest font size (px) at which every line fits `maxW`, capped at `maxPx`. */
function fitSize(ctx, lines, weight, maxW, maxPx) {
  let px = maxPx;
  while (px > 6) {
    ctx.font = `${weight} ${px}px ${FONT}`;
    if (lines.every((l) => ctx.measureText(l).width <= maxW)) break;
    px -= 1;
  }
  return px;
}

/** Text lines centred in a box, each with its own weight and relative size. */
function centred(ctx, items, x, y, w, h) {
  const used = items.filter((i) => i.text?.trim());
  if (!used.length) return;
  const total = used.reduce((s, i) => s + i.rel, 0);
  // first a size from the height, then shrink each line to the width
  const unit = (h * 0.82) / total;
  const sizes = used.map((i) => fitSize(ctx, [i.text.trim()], i.weight, w, Math.floor(unit * i.rel * 0.86)));
  // the lines below the first stay smaller than it, in their proportion
  for (let k = 1; k < sizes.length; k++) sizes[k] = Math.min(sizes[k], Math.floor((sizes[0] * used[k].rel) / used[0].rel));
  const heights = sizes.map((s) => s * 1.18);
  let cy = y + (h - heights.reduce((a, b) => a + b, 0)) / 2;
  ctx.textAlign = 'center';
  ctx.textBaseline = 'middle';
  used.forEach((i, k) => {
    ctx.font = `${i.weight} ${sizes[k]}px ${FONT}`;
    ctx.fillText(i.text.trim(), x + w / 2, cy + heights[k] / 2);
    cy += heights[k];
  });
}

function clear(ctx, w, h) {
  ctx.fillStyle = '#fff';
  ctx.fillRect(0, 0, w, h);
  ctx.fillStyle = '#000';
  ctx.strokeStyle = '#000';
}

/** Box front label: title (bold) and an optional small line, in a double frame. */
export function drawBox(ctx, w, h, dpi, { title = '', subtitle = '', frame = true }) {
  clear(ctx, w, h);
  const u = dpi / 300;
  let pad = 10 * u;
  if (frame) {
    ctx.lineWidth = 6 * u;
    ctx.strokeRect(7 * u, 7 * u, w - 14 * u, h - 14 * u);
    ctx.lineWidth = 2.5 * u;
    ctx.strokeRect(20 * u, 20 * u, w - 40 * u, h - 40 * u);
    pad = 34 * u;
  }
  centred(ctx, [{ text: title, weight: 700, rel: 1 }, { text: subtitle, weight: 400, rel: 0.5 }], pad, pad, w - 2 * pad, h - 2 * pad);
}

/** Project label: name (bold), an extra line and the version, without a frame. */
export function drawProject(ctx, w, h, dpi, { name = '', subtitle = '', version = '', frame = false }) {
  clear(ctx, w, h);
  const u = dpi / 300;
  let pad = 14 * u;
  if (frame) {
    ctx.lineWidth = 4 * u;
    ctx.strokeRect(6 * u, 6 * u, w - 12 * u, h - 12 * u);
    pad = 24 * u;
  }
  centred(
    ctx,
    [{ text: name, weight: 700, rel: 1 }, { text: subtitle, weight: 400, rel: 0.55 }, { text: version, weight: 400, rel: 0.55 }],
    pad,
    pad,
    w - 2 * pad,
    h - 2 * pad,
  );
}

/**
 * Contents list for the lid: cols × rows cells (numbered row by row from the top
 * left, like the drawers), each with its number and text. `outline` draws the
 * cut line around the whole grid and the cell borders.
 */
export function drawContents(ctx, w, h, dpi, { title = '', cols = 2, rows = 4, cells = [], outline = true }) {
  clear(ctx, w, h);
  const u = dpi / 300;
  const m = 6 * u;
  let top = m;
  if (title.trim()) {
    const th = Math.min(60 * u, h * 0.14);
    centred(ctx, [{ text: title, weight: 700, rel: 1 }], m, m, w - 2 * m, th);
    top += th;
  }
  const cw = (w - 2 * m) / cols;
  const ch = (h - top - m) / rows;
  ctx.lineWidth = Math.max(1, 2 * u);
  if (outline) ctx.strokeRect(m, top, w - 2 * m, h - top - m);
  const nrH = Math.min(ch * 0.32, 34 * u);
  const boxW = cw - 12 * u;
  const boxH = ch - nrH - 10 * u;
  // wraps the words at size px; null if they do not fit the cell
  const wrap = (words, px) => {
    ctx.font = `400 ${px}px ${FONT}`;
    const lines = [];
    let cur = '';
    for (const wd of words) {
      const next = cur ? `${cur} ${wd}` : wd;
      if (ctx.measureText(next).width <= boxW || !cur) cur = next;
      else { lines.push(cur); cur = wd; }
    }
    if (cur) lines.push(cur);
    return lines.length * px * 1.2 <= boxH && lines.every((l) => ctx.measureText(l).width <= boxW) ? lines : null;
  };
  const texts = Array.from({ length: cols * rows }, (_, i) => String(cells[i]?.text ?? '').trim().split(/\s+/).filter(Boolean));
  // one text size for all cells: the largest at which every cell fits
  let px = Math.floor(Math.min(boxH / 1.2, 40 * u));
  while (px > 6 && texts.some((wds) => wds.length && !wrap(wds, px))) px--;
  for (let r = 0; r < rows; r++) {
    for (let c = 0; c < cols; c++) {
      const x = m + c * cw;
      const y = top + r * ch;
      if (outline) ctx.strokeRect(x, y, cw, ch);
      ctx.font = `700 ${Math.floor(nrH * 0.8)}px ${FONT}`;
      ctx.textAlign = 'left';
      ctx.textBaseline = 'top';
      ctx.fillText(cells[r * cols + c]?.nr ?? '', x + 6 * u, y + 5 * u);
      const wds = texts[r * cols + c];
      if (!wds.length) continue;
      const lines = wrap(wds, px) ?? [wds.join(' ')];
      ctx.font = `400 ${px}px ${FONT}`;
      lines.forEach((l, k) => ctx.fillText(l, x + 6 * u, y + nrH + 6 * u + k * px * 1.2));
    }
  }
}

/** The canvas as packed 1-bit rows (MSB first, 1 = black), base64. */
export function toBits(canvas) {
  const { width: w, height: h } = canvas;
  const px = canvas.getContext('2d').getImageData(0, 0, w, h).data;
  const rb = Math.ceil(w / 8);
  const out = new Uint8Array(rb * h);
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      const i = (y * w + x) * 4;
      const lum = 0.299 * px[i] + 0.587 * px[i + 1] + 0.114 * px[i + 2];
      if (px[i + 3] > 127 && lum < 128) out[y * rb + (x >> 3)] |= 0x80 >> (x & 7);
    }
  }
  let s = '';
  for (let i = 0; i < out.length; i += 0x8000) s += String.fromCharCode(...out.subarray(i, i + 0x8000));
  return { width: w, height: h, data: btoa(s) };
}

/** Shows the 1-bit result on the canvas (what the printer will print). */
/** The canvas turned a quarter clockwise (PT: drawn along the tape, printed across the head). */
export function rotated(canvas) {
  const out = document.createElement('canvas');
  out.width = canvas.height;
  out.height = canvas.width;
  const ctx = out.getContext('2d');
  ctx.translate(out.width, 0);
  ctx.rotate(Math.PI / 2);
  ctx.drawImage(canvas, 0, 0);
  return out;
}

export function threshold(canvas) {
  const ctx = canvas.getContext('2d');
  const img = ctx.getImageData(0, 0, canvas.width, canvas.height);
  const d = img.data;
  for (let i = 0; i < d.length; i += 4) {
    const v = 0.299 * d[i] + 0.587 * d[i + 1] + 0.114 * d[i + 2] < 128 ? 0 : 255;
    d[i] = d[i + 1] = d[i + 2] = v;
    d[i + 3] = 255;
  }
  ctx.putImageData(img, 0, 0);
}
