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
 * cut line around the whole grid and the cell borders. Cells carrying `col`,
 * `row` (1-based), `w`, `h` (span) and `blocked` follow the box's compartment grid
 * (joined compartments span several cells, blocked ones are hatched).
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
  // the cells laid out: by their own position, else row by row
  const placed = cells.length && cells.every((c) => c.col > 0 && c.row > 0);
  const units = placed
    ? cells.map((c) => ({ ...c, w: c.w || 1, h: c.h || 1 }))
    : Array.from({ length: cols * rows }, (_, i) => ({ ...(cells[i] ?? {}), col: (i % cols) + 1, row: Math.floor(i / cols) + 1, w: 1, h: 1 }));
  for (const c of units) {
    c.boxW = c.w * cw - 12 * u;
    c.boxH = c.h * ch - nrH - 10 * u;
    c.words = c.blocked ? [] : String(c.text ?? '').trim().split(/\s+/).filter(Boolean);
  }
  // wraps the words at size px; null if they do not fit the cell
  const wrap = (c, px) => {
    ctx.font = `400 ${px}px ${FONT}`;
    const lines = [];
    let cur = '';
    for (const wd of c.words) {
      const next = cur ? `${cur} ${wd}` : wd;
      if (ctx.measureText(next).width <= c.boxW || !cur) cur = next;
      else { lines.push(cur); cur = wd; }
    }
    if (cur) lines.push(cur);
    return lines.length * px * 1.2 <= c.boxH && lines.every((l) => ctx.measureText(l).width <= c.boxW) ? lines : null;
  };
  // one text size for all cells: the largest at which every cell fits
  let px = Math.floor(Math.min((ch - nrH - 10 * u) / 1.2, 40 * u));
  while (px > 6 && units.some((c) => c.words.length && !wrap(c, px))) px--;
  for (const c of units) {
    const x = m + (c.col - 1) * cw;
    const y = top + (c.row - 1) * ch;
    const cwi = c.w * cw, chi = c.h * ch;
    if (outline) ctx.strokeRect(x, y, cwi, chi);
    ctx.font = `700 ${Math.floor(nrH * 0.8)}px ${FONT}`;
    ctx.textAlign = 'left';
    ctx.textBaseline = 'top';
    if (c.blocked) {
      // hatched behind its number: nothing goes in here
      ctx.save();
      ctx.beginPath();
      ctx.rect(x, y, cwi, chi);
      ctx.clip();
      ctx.lineWidth = Math.max(1, 2 * u);
      for (let d = -chi; d < cwi; d += 14 * u) { ctx.moveTo(x + d, y + chi); ctx.lineTo(x + d + chi, y); }
      ctx.stroke();
      ctx.restore();
      if (c.nr) {
        const w = ctx.measureText(String(c.nr)).width;
        ctx.save();
        ctx.fillStyle = '#fff';
        ctx.fillRect(x + 4 * u, y + 3 * u, w + 4 * u, nrH * 0.8 + 4 * u);
        ctx.restore();
        ctx.fillText(String(c.nr), x + 6 * u, y + 5 * u);
      }
      continue;
    }
    ctx.fillText(c.nr ?? '', x + 6 * u, y + 5 * u);
    if (!c.words.length) continue;
    const lines = wrap(c, px) ?? [c.words.join(' ')];
    ctx.font = `400 ${px}px ${FONT}`;
    lines.forEach((l, k) => ctx.fillText(l, x + 6 * u, y + nrH + 6 * u + k * px * 1.2));
  }
}

/**
 * One compartment label at (x, y), w × h dots: the drawer number inverted (white
 * on a black block over the full height, left), its contents beside it (up to
 * three lines, as large as fits), the cut line around it with `outline`.
 */
export function drawFach(ctx, x, y, w, h, dpi, { nr = '', text = '', outline = true }) {
  const u = dpi / 300;
  ctx.fillStyle = '#000';
  ctx.strokeStyle = '#000';
  const lw = outline ? Math.max(1, 2 * u) : 0;
  if (outline) {
    ctx.lineWidth = lw;
    ctx.strokeRect(x + lw / 2, y + lw / 2, w - lw, h - lw);
  }
  const pad = Math.max(2, (outline ? 6 : 3) * u);
  const ih = h - 2 * pad;
  let left = x + pad;
  ctx.textBaseline = 'middle';
  ctx.textAlign = 'left';
  const n = String(nr).trim();
  if (n) {
    // the block fills the field's height, a narrow white gap inside the outline
    // keeps the cut line visible between neighbouring fields
    const gap = outline ? Math.max(2, Math.round(5 * u)) : 0;
    const bx = x + lw + gap;
    const by = y + lw + gap;
    const bh = h - 2 * (lw + gap);
    // a third smaller than the block would allow: an orientation, the contents need the room
    const px = fitSize(ctx, [n], 700, w * 0.17, Math.floor(bh * 0.47));
    ctx.font = `700 ${px}px ${FONT}`;
    const bw = Math.ceil(ctx.measureText(n).width + 2 * Math.max(3, 4 * u));
    ctx.fillRect(bx, by, bw, bh);
    ctx.fillStyle = '#fff';
    ctx.textAlign = 'center';
    ctx.fillText(n, bx + bw / 2, y + h / 2);
    ctx.fillStyle = '#000';
    ctx.textAlign = 'left';
    left = bx + bw + pad;
  }
  const words = String(text).trim().split(/\s+/).filter(Boolean);
  const tw = x + w - pad - left;
  if (!words.length || tw < 4) return;
  // one, two or three lines: the split that allows the largest text
  const caps = [0.62, 0.44, 0.29];
  let px = fitSize(ctx, [words.join(' ')], 400, tw, Math.floor(ih * caps[0]));
  let lines = [words.join(' ')];
  const splits = (from, parts) => {
    if (parts === 1) return [[words.slice(from).join(' ')]];
    const out = [];
    for (let k = from + 1; k <= words.length - parts + 1; k++) {
      for (const rest of splits(k, parts - 1)) out.push([words.slice(from, k).join(' '), ...rest]);
    }
    return out;
  };
  for (let n = 2; n <= Math.min(3, words.length); n++) {
    for (const cand of splits(0, n)) {
      const p = fitSize(ctx, cand, 400, tw, Math.floor(ih * caps[n - 1]));
      if (p > px) { px = p; lines = cand; }
    }
  }
  ctx.font = `400 ${px}px ${FONT}`;
  const lh = px * 1.15;
  lines.forEach((l, k) => ctx.fillText(l, left, y + h / 2 + (k - (lines.length - 1) / 2) * lh));
}

function blank(w, h) {
  const c = document.createElement('canvas');
  c.width = Math.max(1, Math.round(w));
  c.height = Math.max(1, Math.round(h));
  const ctx = c.getContext('2d');
  clear(ctx, c.width, c.height);
  return c;
}

/**
 * The pages of a compartment label job as canvases in display orientation (as
 * the preview shows them; PT pages run along the tape). `cells`: [{ nr, text }]
 * in print order. PT and die-cut media: one label per page. Endless QL: the
 * fields as a grid to cut out (`turn`: fields across the tape, text turned),
 * pages of at most 300 mm. Returns { pages, at } where at[i] = [{ page, x, y, w, h }]
 * gives where cell i sits (for picking in the preview).
 */
export function fachPages(cells, { across, dpi, pt, dieLength, fw, fh, turn, outline }) {
  const pages = [];
  const at = [];
  const fwD = dots(fw, dpi);
  const fhD = dots(fh, dpi);
  if (pt || dieLength) {
    cells.forEach((c, i) => {
      // PT: as long as the field, the tape's height; die-cut: the label, the field centred in it
      // (PT: at least Brother's shortest label, 12.7 mm, the field centred)
      const pw = pt ? Math.max(fwD, dots(13, dpi)) : across;
      const ph = pt ? across : dieLength;
      const w = pt ? fwD : Math.min(fwD, across);
      const h = pt ? across : Math.min(fhD, dieLength);
      const cv = blank(pw, ph);
      const x = (pw - w) / 2;
      const y = (ph - h) / 2;
      drawFach(cv.getContext('2d'), x, y, w, h, dpi, { ...c, outline });
      pages.push(cv);
      at.push({ page: i, x, y, w, h });
    });
    return { pages, at };
  }
  const cellA = Math.min(across, turn ? fhD : fwD);
  const cellL = turn ? fwD : fhD;
  const cols = Math.max(1, Math.floor(across / cellA));
  const perPage = cols * Math.max(1, Math.floor(dots(300, dpi) / cellL));
  const x0 = Math.floor((across - cols * cellA) / 2);
  for (let first = 0; first < cells.length; first += perPage) {
    const part = cells.slice(first, first + perPage);
    const rows = Math.ceil(part.length / cols);
    const cv = blank(across, Math.max(dots(13, dpi), rows * cellL));
    const ctx = cv.getContext('2d');
    part.forEach((c, k) => {
      const x = x0 + (k % cols) * cellA;
      const y = Math.floor(k / cols) * cellL;
      if (turn) {
        ctx.save();
        ctx.translate(x + cellA, y);
        ctx.rotate(Math.PI / 2);
        drawFach(ctx, 0, 0, cellL, cellA, dpi, { ...c, outline });
        ctx.restore();
      } else {
        drawFach(ctx, x, y, cellA, cellL, dpi, { ...c, outline });
      }
      at.push({ page: pages.length, x, y, w: cellA, h: cellL });
    });
    pages.push(cv);
  }
  return { pages, at };
}

// ---- Kanban card: one card per variant, 8 pt lines and a Code 128 ----

// Code 128 symbols 0–106 as 11 modules (bar = 1); 106 is the stop (13 modules).
const C128 = [
  '11011001100', '11001101100', '11001100110', '10010011000', '10010001100', '10001001100', '10011001000', '10011000100', '10001100100', '11001001000',
  '11001000100', '11000100100', '10110011100', '10011011100', '10011001110', '10111001100', '10011101100', '10011100110', '11001110010', '11001011100',
  '11001001110', '11011100100', '11001110100', '11101101110', '11101001100', '11100101100', '11100100110', '11101100100', '11100110100', '11100110010',
  '11011011000', '11011000110', '11000110110', '10100011000', '10001011000', '10001000110', '10110001000', '10001101000', '10001100010', '11010001000',
  '11000101000', '11000100010', '10110111000', '10110001110', '10001101110', '10111011000', '10111000110', '10001110110', '11101110110', '11010001110',
  '11000101110', '11011101000', '11011100010', '11011101110', '11101011000', '11101000110', '11100010110', '11101101000', '11101100010', '11100011010',
  '11101111010', '11001000010', '11110001010', '10100110000', '10100001100', '10010110000', '10010000110', '10000101100', '10000100110', '10110010000',
  '10110000100', '10011010000', '10011000010', '10000110100', '10000110010', '11000010010', '11001010000', '11110111010', '11000010100', '10001111010',
  '10100111100', '10010111100', '10010011110', '10111100100', '10011110100', '10011110010', '11110100100', '11110010100', '11110010010', '11011011110',
  '11011110110', '11110110110', '10101111000', '10100011110', '10001011110', '10111101000', '10111100010', '11110101000', '11110100010', '10111011110',
  '10111101110', '11101011110', '11110101110', '11010000100', '11010010000', '11010011100', '1100011101011',
];

/** Modules (1 = bar) of `text` in Code 128 set B (printable ASCII), with checksum. */
export function code128(text) {
  const vals = [...text].map((c) => {
    const v = c.charCodeAt(0) - 32;
    if (v < 0 || v > 94) throw new Error(`Zeichen „${c}“ ist in Code 128 B nicht darstellbar`);
    return v;
  });
  const sum = vals.reduce((s, v, i) => s + v * (i + 1), 104);
  return [104, ...vals, sum % 103, 106].map((v) => C128[v]).join('');
}

/** Words of `text` wrapped to lines no wider than `maxW` (long words are cut). */
function wrap(ctx, text, maxW) {
  const lines = [];
  for (const para of String(text ?? '').split(/\r?\n/)) {
    let line = '';
    for (const word of para.split(/\s+/).filter(Boolean)) {
      const next = line ? `${line} ${word}` : word;
      if (ctx.measureText(next).width <= maxW) { line = next; continue; }
      if (line) lines.push(line);
      line = word;
      while (ctx.measureText(line).width > maxW && line.length > 1) {
        let k = line.length - 1;
        while (k > 1 && ctx.measureText(line.slice(0, k)).width > maxW) k--;
        lines.push(line.slice(0, k));
        line = line.slice(k);
      }
    }
    if (line) lines.push(line);
  }
  return lines;
}

/** `text` shortened with an ellipsis to fit `maxW`. */
function cut(ctx, text, maxW) {
  if (ctx.measureText(text).width <= maxW) return text;
  let k = text.length;
  while (k > 1 && ctx.measureText(`${text.slice(0, k)}…`).width > maxW) k--;
  return `${text.slice(0, k)}…`;
}

/**
 * Kanban card of a variant: part (bold), then label: value lines in 8 pt, the
 * note wrapped into what room is left, and at the bottom the Code 128 of
 * `code` with the code in plain text. `rows`: [[label, value, short label], …],
 * most important first; on the card the short label is used. `spread`: dots the
 * printer adds to every stroke. Sets canvas.keep (the barcode, not to be thinned)
 * and canvas.warn = 'barcode' when card and code do not fit together.
 */
export function drawKanban(ctx, w, h, dpi, { title = '', rows = [], note = '', code = '', outline = true, spread = 0 }) {
  clear(ctx, w, h);
  ctx.canvas.keep = null;
  ctx.canvas.warn = null;
  const u = dpi / 300;
  const pt = (n) => Math.round((n * dpi) / 72); // points to dots
  let pad = Math.round(12 * u);
  if (outline) {
    ctx.lineWidth = Math.max(2, Math.round(3 * u));
    ctx.strokeRect(5 * u, 5 * u, w - 10 * u, h - 10 * u);
    pad = Math.round(20 * u);
  }
  const x = pad;
  const maxW = w - 2 * pad;
  const small = pt(8);
  const lh = Math.round(small * 1.2);

  // the barcode first: it has to fit, the text takes the rest. The printer
  // thickens every stroke by `spread` dots on pale media; the bars are drawn
  // narrower by as much (and left out of the thinning, see thin's `keep`), so
  // bars and gaps come out at their width. A module needs room for that.
  let bottom = h - pad;
  if (code) {
    const mods = code128(code);
    const quiet = 10;
    // a module at least twice the spread wide, else the gaps print shut
    const minMw = Math.max(1, 2 * spread);
    const fitMw = Math.floor(maxW / (mods.length + 2 * quiet));
    // full compensation needs 2 × spread + 1 where it fits
    const mw = Math.max(minMw, Math.min(Math.max(Math.round(4 * u), fitMw >= 2 * spread + 1 ? 2 * spread + 1 : minMw), fitMw));
    const bw = mods.length * mw;
    // scanners want a quiet zone of 10 modules; 6 still read reliably
    if (bw + 2 * 6 * mw > maxW) ctx.canvas.warn = 'barcode';
    // narrower by what the printer adds, but at least one dot stays: with a
    // module of exactly 2 × spread a bar still comes out 1 dot wider
    const narrow = Math.min(2 * spread, mw - 1);
    const lft = Math.floor(narrow / 2);
    const bx = Math.round(x + (maxW - bw) / 2); // centred: the quiet zone on both sides
    const textH = pt(7);
    // 5–8 mm high: a small card keeps room for its lines
    const barH = Math.round(Math.min(8, Math.max(5, (mm(h, dpi) * 0.2))) * dpi / 25.4);
    ctx.font = `400 ${textH}px ${FONT}`;
    ctx.textAlign = 'center';
    ctx.textBaseline = 'alphabetic';
    const yText = bottom;
    ctx.fillText(code, bx + bw / 2, yText);
    const yBar = yText - textH - Math.round(3 * u) - barH;
    for (let i = 0; i < mods.length; ) {
      let k = i;
      while (k < mods.length && mods[k] === mods[i]) k++;
      if (mods[i] === '1') ctx.fillRect(bx + i * mw + lft, yBar, (k - i) * mw - narrow, barH);
      i = k;
    }
    ctx.canvas.keep = { x: bx, y: yBar, w: bw, h: barH };
    bottom = yBar - Math.round(6 * u);
  }

  ctx.textAlign = 'left';
  ctx.textBaseline = 'top';
  let y = pad;
  if (title) {
    const big = fitSize(ctx, [title], 700, maxW, pt(mm(h, dpi) < 40 ? 9 : 11));
    if (y + big <= bottom) {
      ctx.font = `700 ${big}px ${FONT}`;
      ctx.fillText(cut(ctx, title, maxW), x, y);
      y += Math.round(big * 1.25);
    } else ctx.canvas.warn = 'barcode';
  }
  const room = () => y + lh <= bottom;
  // labels in a column as wide as the widest one
  ctx.font = `700 ${small}px ${FONT}`;
  const used = rows.filter(([, v]) => String(v ?? '').trim()).map(([l, v, short]) => [short || l, v]);
  const lw = used.length ? Math.max(...used.map(([l]) => ctx.measureText(l).width)) + Math.round(8 * u) : 0;
  // a value too long for its line goes on in the next ones (up to three), never cut
  // off while there is room: order numbers have to stay whole
  for (const [l, v] of used) {
    if (!room()) break;
    ctx.font = `700 ${small}px ${FONT}`;
    ctx.fillText(l, x, y);
    ctx.font = `400 ${small}px ${FONT}`;
    const lines = wrap(ctx, String(v).trim(), maxW - lw);
    lines.slice(0, 3).forEach((line, i) => {
      if (i > 0 && !room()) return;
      const more = (i === 2 && lines.length > 3) || (i < lines.length - 1 && y + 2 * lh > bottom);
      ctx.fillText(more ? cut(ctx, `${line} …`, maxW - lw) : line, x + lw, y);
      y += lh;
    });
  }
  if (String(note ?? '').trim()) {
    ctx.font = `400 ${small}px ${FONT}`;
    const lines = wrap(ctx, note, maxW);
    y += Math.round(lh * 0.25);
    lines.forEach((line, i) => {
      if (!room()) return;
      const last = i < lines.length - 1 && y + 2 * lh > bottom;
      ctx.fillText(last ? cut(ctx, `${line} …`, maxW) : line, x, y);
      y += lh;
    });
  }
}

/** A single label (box, contents list, project, Kanban card) drawn on a fresh canvas. */
export function singlePage(kind, w, h, dpi, opts) {
  const cv = blank(w, h);
  const ctx = cv.getContext('2d');
  if (kind === 'inhalt') drawContents(ctx, w, h, dpi, opts);
  else if (kind === 'projekt') drawProject(ctx, w, h, dpi, opts);
  else if (kind === 'kanban') drawKanban(ctx, w, h, dpi, opts);
  else drawBox(ctx, w, h, dpi, opts);
  return cv;
}

// ---- 1-bit masks: { w, h, m } with m[y * w + x] = 1 for black ----

/** The canvas as a 1-bit mask (threshold 50 %, transparent = white). */
export function maskOf(canvas) {
  const { width: w, height: h } = canvas;
  const px = canvas.getContext('2d').getImageData(0, 0, w, h).data;
  const m = new Uint8Array(w * h);
  for (let i = 0; i < w * h; i++) {
    const lum = 0.299 * px[4 * i] + 0.587 * px[4 * i + 1] + 0.114 * px[4 * i + 2];
    m[i] = px[4 * i + 3] > 127 && lum < 128 ? 1 : 0;
  }
  return { w, h, m, keep: canvas.keep ?? null, warn: canvas.warn ?? null };
}

/** Paints the mask on the canvas (black and white), e.g. as the print preview. */
export function paint(canvas, { w, h, m }) {
  canvas.width = w;
  canvas.height = h;
  const ctx = canvas.getContext('2d');
  const img = ctx.createImageData(w, h);
  for (let i = 0; i < w * h; i++) {
    const v = m[i] ? 0 : 255;
    img.data[4 * i] = img.data[4 * i + 1] = img.data[4 * i + 2] = v;
    img.data[4 * i + 3] = 255;
  }
  ctx.putImageData(img, 0, 0);
}

/** Strokes thickened by r dots on every side, as the server does for the medium (square). */
export function dilate({ w, h, m }, r) {
  if (!r) return { w, h, m };
  const across = new Uint8Array(w * h);
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      if (!m[y * w + x]) continue;
      for (let xx = Math.max(0, x - r); xx <= Math.min(w - 1, x + r); xx++) across[y * w + xx] = 1;
    }
  }
  const out = new Uint8Array(w * h);
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      if (!across[y * w + x]) continue;
      for (let yy = Math.max(0, y - r); yy <= Math.min(h - 1, y + r); yy++) out[yy * w + x] = 1;
    }
  }
  return { w, h, m: out };
}

/**
 * The counterpart to dilate: r layers taken off every stroke (Zhang-Suen thinning,
 * r rounds), so that the server's thickening brings the design back to its drawn
 * weight. Unlike a plain erosion it never removes a stroke: thin lines and small
 * text keep a core of one dot.
 */
export function thin({ w, h, m, keep = null, warn = null }, r) {
  const a = Uint8Array.from(m);
  // `keep`: a rectangle drawn already to its printed width (a barcode)
  const kept = (x, y) => keep && x >= keep.x && x < keep.x + keep.w && y >= keep.y && y < keep.y + keep.h;
  const at = (x, y) => (x < 0 || y < 0 || x >= w || y >= h ? 0 : a[y * w + x]);
  for (let round = 0; round < r; round++) {
    for (let pass = 0; pass < 2; pass++) {
      const del = [];
      for (let y = 0; y < h; y++) {
        for (let x = 0; x < w; x++) {
          if (!a[y * w + x] || kept(x, y)) continue;
          // neighbours P2..P9 clockwise from the top
          const n = [at(x, y - 1), at(x + 1, y - 1), at(x + 1, y), at(x + 1, y + 1), at(x, y + 1), at(x - 1, y + 1), at(x - 1, y), at(x - 1, y - 1)];
          const b = n.reduce((s, v) => s + v, 0);
          if (b < 2 || b > 6) continue;
          let t = 0;
          for (let k = 0; k < 8; k++) if (!n[k] && n[(k + 1) % 8]) t++;
          if (t !== 1) continue;
          const [p2, , p4, , p6, , p8] = n;
          if (pass === 0 ? p2 * p4 * p6 || p4 * p6 * p8 : p2 * p4 * p8 || p2 * p6 * p8) continue;
          del.push(y * w + x);
        }
      }
      for (const i of del) a[i] = 0;
    }
  }
  return { w, h, m: a, keep, warn };
}

/** The mask turned a quarter clockwise (PT: drawn along the tape, printed across the head). */
export function rotate({ w, h, m }) {
  const out = new Uint8Array(w * h);
  // source (x, y) lands at (h - 1 - y, x) in the h × w result
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) out[x * h + (h - 1 - y)] = m[y * w + x];
  return { w: h, h: w, m: out };
}

/** The mask as packed 1-bit rows (MSB first, 1 = black), base64. */
export function bitsOf({ w, h, m }) {
  const rb = Math.ceil(w / 8);
  const out = new Uint8Array(rb * h);
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) if (m[y * w + x]) out[y * rb + (x >> 3)] |= 0x80 >> (x & 7);
  let s = '';
  for (let i = 0; i < out.length; i += 0x8000) s += String.fromCharCode(...out.subarray(i, i + 0x8000));
  return { width: w, height: h, data: btoa(s) };
}

/**
 * Dots the server thickens strokes by for a medium (see dense_print in
 * printers.rs): its print strength 0–3, unset 3 for cardboard and media to be
 * cut out; levels 2 and 3 thicken by 1 and 2 dots.
 */
export function thickening(medium) {
  if (!medium) return 0;
  const level = medium.kraeftig ?? (/karton/i.test(medium.material ?? '') || medium.ausschneiden === 1 ? 3 : 0);
  return Math.max(0, Math.min(3, level) - 1);
}
