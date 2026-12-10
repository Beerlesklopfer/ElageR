// SPDX-FileCopyrightText: 2026 ElageR contributors
// SPDX-License-Identifier: AGPL-3.0-only
// HTML of the visual wiki editor → Markdown as stored in `wissen.Beschreibung`.
//
// The text is shared with EleLa, which shows it as plain text: the Markdown stays
// plain and readable (`- ` lists, `#` headings, no HTML ever). Mirrors what the
// server renders (src/domain/wiki.rs): GFM tables, `~~`, task lists, wiki links
// `[[target]]` / `[[target|label]]`, single line breaks as breaks, links only to
// http(s), mailto and in-app addresses, pictures only from ElageR itself.
import TurndownService from 'turndown';

/** Same rule as `safe_url` on the server. */
export function safeUrl(url) {
  return /^\s*(https?:\/\/|mailto:|#\/)/i.test(url ?? '');
}
/** Same rule as `own_image` on the server: `/api/photos/…`, `#/…`, never another host. */
export function ownImage(url) {
  const u = (url ?? '').trim();
  return u.startsWith('#/') || (u.startsWith('/') && !u.startsWith('//') && !u.includes('\\'));
}

// marks a text node that begins a line (only there "# ", "- ", "1. " … mean something)
const LINE_START = '\uE000';
const BLOCKS = new Set(['P', 'LI', 'H1', 'H2', 'H3', 'H4', 'H5', 'H6', 'TD', 'TH', 'BLOCKQUOTE', 'DIV', 'BODY', 'UL', 'OL', 'TABLE', 'TR', 'PRE', 'HR']);

/** Prefixes LINE_START to every text node that begins a line of the Markdown. */
function markLineStarts(root) {
  const doc = root.ownerDocument ?? root;
  const walker = doc.createTreeWalker(root, 4 /* NodeFilter.SHOW_TEXT */);
  const texts = [];
  for (let n = walker.nextNode(); n; n = walker.nextNode()) texts.push(n);
  for (const n of texts) {
    if (!n.nodeValue.trim() || n.parentNode?.closest?.('pre, code, [data-wiki]')) continue;
    // walk back to the previous text, <br> or block boundary
    let start = true;
    let cur = n;
    while (cur) {
      let prev = cur.previousSibling;
      while (prev && prev.nodeType !== 1 && !(prev.nodeType === 3 && prev.nodeValue.trim())) prev = prev.previousSibling;
      if (prev) {
        start = prev.nodeName === 'BR' || BLOCKS.has(prev.nodeName);
        break;
      }
      cur = cur.parentNode;
      if (!cur || BLOCKS.has(cur.nodeName)) break;
    }
    if (start) n.nodeValue = LINE_START + n.nodeValue.replace(/^\s+/, '');
  }
}

// `[[…]]` typed as text in the editor stays a wiki link
const WIKI_TEXT = /\[\[[^[\]\n]+\]\]/g;

/**
 * Escapes text so it stays text, but only where Markdown would read it otherwise:
 * EleLa shows the raw text, so "LM317_T" or "5 * 3" stay as they are.
 */
export function escapeText(s) {
  // LINE_START: marked by markLineStarts, the text begins a line
  const atLineStart = s.startsWith(LINE_START);
  if (atLineStart) s = s.slice(1);
  // keep typed wiki links: escape the parts between them only
  let out = '';
  let last = 0;
  for (const m of s.matchAll(WIKI_TEXT)) {
    out += escapeInline(s.slice(last, m.index), atLineStart && last === 0) + m[0];
    last = m.index + m[0].length;
  }
  return out + escapeInline(s.slice(last), atLineStart && last === 0);
}

function escapeInline(s, atStart) {
  if (!s) return s;
  // one replacement at a time: the callbacks look at their neighbours in `str`
  s = s.replace(/\\(?=[!-/:-@[-`{-~])/g, '\\\\');
  s = s.replace(/`/g, '\\`');
  // * and _ only where they could open or close emphasis
  s = s.replace(/\*/g, (m, i, str) => (/\s/.test(str[i - 1] ?? ' ') && /\s/.test(str[i + 1] ?? ' ') ? m : '\\*'));
  s = s.replace(/_/g, (m, i, str) => (/[\p{L}\p{N}]/u.test(str[i - 1] ?? '') && /[\p{L}\p{N}]/u.test(str[i + 1] ?? '') ? m : '\\_'));
  // [ only where a link or link definition could form: "[x](", "[x][", "[x]:"
  s = s.replace(/\[/g, (m, i, str) => {
    const j = str.indexOf(']', i);
    return j > i && '([:'.includes(str[j + 1] ?? '-') ? '\\[' : m;
  });
  // HTML tags, autolinks and entities stay text
  s = s.replace(/<(?=[A-Za-z/!?])/g, '\\<');
  s = s.replace(/&(?=#?\w+;)/g, '\\&');
  // ~ only when there are two (strikethrough)
  if ((s.match(/~/g) ?? []).length > 1) s = s.replace(/~/g, '\\~');
  if (atStart) {
    s = s
      .replace(/^(\s*)(#{1,6})(?=\s|$)/, '$1\\$2')
      .replace(/^(\s*)>/, '$1\\>')
      .replace(/^(\s*)([-+*])(?=\s|$)/, '$1\\$2')
      .replace(/^(\s*\d+)([.)])(?=\s|$)/, '$1\\$2')
      .replace(/^(\s*)(=+|-+)\s*$/, '$1\\$2');
  }
  return s;
}

const isWiki = (n) => (n.nodeName === 'A' || n.nodeName === 'SPAN') && n.getAttribute('data-wiki') && n.getAttribute('data-target') !== null;

/** The wiki link an element of the editor stands for. */
export function wikiSource(target, text, explicit) {
  target = (target ?? '').replace(/[<>[\]|\n]/g, '').trim();
  text = (text ?? '').replace(/\s+/g, ' ').replace(/[<>]/g, '').replace(/\]\]/g, '] ]').trim();
  if (!target) return text;
  return explicit && text && text !== target ? `[[${target}|${text}]]` : `[[${target}]]`;
}

/** Text of a <pre>: <br> are line breaks. */
function preText(node) {
  const c = node.cloneNode(true);
  for (const br of Array.from(c.getElementsByTagName('br'))) br.parentNode.replaceChild(c.ownerDocument.createTextNode('\n'), br);
  return c.textContent.replace(/\n$/, '');
}

function cellText(content) {
  return content.replace(/\n+/g, ' ').replace(/(^|[^\\])\|/g, '$1\\|').trim();
}

function alignOf(cell) {
  const a = (cell.getAttribute('style') ?? '').match(/text-align:\s*(left|center|right)/i)?.[1]?.toLowerCase() ?? cell.getAttribute('align');
  return a === 'center' ? ':---:' : a === 'right' ? '---:' : a === 'left' ? ':---' : '---';
}

function rowsOf(table) {
  return Array.from(table.rows ?? table.querySelectorAll('tr'));
}

export function createTurndown() {
  const td = new TurndownService({
    headingStyle: 'atx',
    hr: '---',
    bulletListMarker: '-',
    codeBlockStyle: 'fenced',
    fence: '```',
    emDelimiter: '*',
    strongDelimiter: '**',
    linkStyle: 'inlined',
    // the server renders single line breaks as breaks (EleLa's plain texts)
    br: '',
  });
  td.escape = escapeText;
  td.remove(['script', 'style', 'iframe', 'object', 'embed', 'noscript', 'template', 'head']);

  td.addRule('heading', {
    filter: ['h1', 'h2', 'h3', 'h4', 'h5', 'h6'],
    replacement: (content, node) => {
      const text = content.replace(/\s*\n\s*/g, ' ').trim();
      return text ? `\n\n${'#'.repeat(Number(node.nodeName[1]))} ${text}\n\n` : '';
    },
  });

  td.addRule('strikethrough', {
    filter: ['del', 's', 'strike'],
    replacement: (content) => (content.trim() ? `~~${content}~~` : content),
  });

  // lists: "- item" / "1. item", nested content indented to the text column
  td.addRule('listItem', {
    filter: 'li',
    replacement: (content, node) => {
      const parent = node.parentNode;
      let prefix = '- ';
      if (parent?.nodeName === 'OL') {
        const start = Number(parent.getAttribute('start')) || 1;
        prefix = `${start + Array.prototype.indexOf.call(parent.children, node)}. `;
      }
      content = content
        .replace(/^\n+/, '')
        .replace(/\n+$/, '\n')
        // task list: "[x] text" with exactly one space
        .replace(/^\[( |x)\]\s*/, '[$1] ')
        .replace(/\n/gm, `\n${' '.repeat(prefix.length)}`);
      return prefix + content + (node.nextSibling && !/\n$/.test(content) ? '\n' : '');
    },
  });

  // task list checkbox at the start of a list item
  td.addRule('taskCheckbox', {
    filter: (node) => node.nodeName === 'INPUT',
    replacement: (_content, node) => {
      if ((node.getAttribute('type') ?? '').toLowerCase() !== 'checkbox') return '';
      let box = node.parentNode;
      if (box?.nodeName === 'P' && box.parentNode?.nodeName === 'LI' && box.parentNode.firstElementChild === box) box = box.parentNode;
      if (box?.nodeName !== 'LI') return '';
      return node.hasAttribute('checked') || node.checked ? '[x] ' : '[ ] ';
    },
  });

  // fenced code blocks, also a bare <pre> (the editor's "Code" block)
  td.addRule('codeBlock', {
    filter: 'pre',
    replacement: (_content, node) => {
      const code = node.firstElementChild?.nodeName === 'CODE' && node.children.length === 1 ? node.firstElementChild : null;
      const lang = (((code ?? node).getAttribute('class') ?? '').match(/language-([\w+#.-]+)/) ?? [])[1] ?? '';
      const text = preText(code ?? node);
      const runs = text.match(/`{3,}/g) ?? [];
      const fence = '`'.repeat(Math.max(3, ...runs.map((r) => r.length + 1)));
      return `\n\n${fence}${lang}\n${text}\n${fence}\n\n`;
    },
  });

  // GFM pipe tables; the first row is the header row
  td.addRule('tableCell', {
    filter: ['th', 'td'],
    replacement: (content, node) => {
      const first = !node.previousElementSibling;
      return `${first ? '| ' : ' '}${cellText(content)} |`;
    },
  });
  td.addRule('tableRow', {
    filter: 'tr',
    replacement: (content, node) => {
      const table = node.closest('table');
      const rows = table ? rowsOf(table) : [];
      let out = `\n${content.trim() || '|  |'}`;
      if (rows[0] === node) out += `\n| ${Array.from(node.cells).map(alignOf).join(' | ')} |`;
      return out;
    },
  });
  td.addRule('tableSection', {
    filter: ['thead', 'tbody', 'tfoot'],
    replacement: (content) => content,
  });
  td.addRule('table', {
    filter: 'table',
    replacement: (content) => `\n\n${content.replace(/^\n+/, '')}\n\n`,
  });
  td.addRule('tableCaption', { filter: ['caption', 'colgroup', 'col'], replacement: () => '' });

  td.addRule('link', {
    filter: (node) => node.nodeName === 'A' && node.getAttribute('href') !== null,
    replacement: (content, node) => {
      const href = node.getAttribute('href').trim();
      if (!safeUrl(href) || !content.trim()) return content;
      const url = href.replace(/[ ()<>]/g, (c) => encodeURIComponent(c));
      if (/^(https?|mailto):/i.test(href) && node.textContent.trim() === href) return `<${url}>`;
      const title = node.getAttribute('title');
      return `[${content}](${url}${title ? ` "${title.replace(/"/g, '\\"')}"` : ''})`;
    },
  });

  td.addRule('image', {
    filter: 'img',
    replacement: (_content, node) => {
      const src = (node.getAttribute('src') ?? '').trim();
      const alt = escapeText((node.getAttribute('alt') ?? '').replace(/\s+/g, ' ')).replace(/\]/g, '\\]');
      const url = src.replace(/[ ()<>]/g, (c) => encodeURIComponent(c));
      if (src && ownImage(src)) return `![${alt}](${url})`;
      // a picture from another server becomes a link, as the server shows it
      if (src && safeUrl(src)) return `[${alt || url}](${url})`;
      return alt;
    },
  });

  // wiki links last: they win over the link rule
  td.addRule('wikiLink', {
    filter: (node) => isWiki(node),
    replacement: (_content, node) => {
      const text = node.textContent;
      const shown = node.getAttribute('data-shown');
      const explicit = node.hasAttribute('data-label') || (shown !== null && text.trim() !== shown.trim());
      return wikiSource(node.getAttribute('data-target'), text, explicit);
    },
  });
  return td;
}

let shared;
/** Markdown of the editor's HTML. */
export function htmlToMarkdown(html) {
  shared ??= createTurndown();
  let input = html ?? '';
  if (typeof DOMParser !== 'undefined') {
    const body = new DOMParser().parseFromString(`<!DOCTYPE html><html><body>${input}</body></html>`, 'text/html').body;
    markLineStarts(body);
    input = body;
  }
  return shared
    .turndown(input)
    .replaceAll(LINE_START, '')
    .replace(/\u00a0/g, ' ')
    .replace(/[ \t]+$/gm, '')
    .replace(/\n{3,}/g, '\n\n')
    .trim();
}
