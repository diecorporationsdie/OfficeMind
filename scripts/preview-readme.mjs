// SPDX-License-Identifier: AGPL-3.0-or-later
// OfficeMind — dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.

/**
 * Local README preview.
 *
 * Renders `README.md` to a GitHub-flavoured HTML page and captures a screenshot,
 * so the marketing copy can be reviewed as readers will actually see it.
 *
 * Uses a minimal built-in Markdown renderer (no dependencies) covering what the
 * README uses: headings, bold, inline code, links, images, tables, fenced code,
 * blockquotes, lists, and horizontal rules.
 *
 * Usage: node scripts/preview-readme.mjs [outPng]
 */

import { spawn } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import process from 'node:process';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const OUT_PNG = process.argv[2] ?? path.join(ROOT, 'docs', 'screenshots', '_readme-preview.png');
const PREVIEW_HTML = path.join(ROOT, '_readme_preview.html');
const PORT = 9355;

const escapeHtml = (s) =>
  s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');

/** Render inline Markdown (images, links, bold, inline code). */
function inline(text) {
  let s = escapeHtml(text);
  // Images first so `![alt](src)` is not mistaken for a link.
  s = s.replace(/!\[([^\]]*)\]\(([^)\s]+)\)/g, '<img alt="$1" src="$2">');
  s = s.replace(/\[([^\]]+)\]\(([^)\s]+)\)/g, '<a href="$2">$1</a>');
  s = s.replace(/`([^`]+)`/g, '<code>$1</code>');
  s = s.replace(/\*\*([^*]+)\*\*/g, '<strong>$1</strong>');
  s = s.replace(/(^|\s)\*([^*]+)\*/g, '$1<em>$2</em>');
  return s;
}

function render(md) {
  const lines = md.replace(/\r\n/g, '\n').split('\n');
  const out = [];
  let i = 0;

  const flushParagraph = (buf) => {
    if (buf.length === 0) return;
    out.push(`<p>${inline(buf.join(' '))}</p>`);
    buf.length = 0;
  };

  const paragraph = [];

  while (i < lines.length) {
    const line = lines[i];

    // Fenced code
    if (/^```/.test(line)) {
      flushParagraph(paragraph);
      const lang = line.slice(3).trim();
      const body = [];
      i += 1;
      while (i < lines.length && !/^```/.test(lines[i])) {
        body.push(lines[i]);
        i += 1;
      }
      i += 1;
      out.push(
        `<pre><code${lang ? ` class="language-${escapeHtml(lang)}"` : ''}>${escapeHtml(
          body.join('\n'),
        )}</code></pre>`,
      );
      continue;
    }

    // Horizontal rule
    if (/^---+\s*$/.test(line)) {
      flushParagraph(paragraph);
      out.push('<hr>');
      i += 1;
      continue;
    }

    // Heading
    const h = /^(#{1,6})\s+(.*)$/.exec(line);
    if (h) {
      flushParagraph(paragraph);
      const level = h[1].length;
      out.push(`<h${level}>${inline(h[2])}</h${level}>`);
      i += 1;
      continue;
    }

    // Blockquote
    if (/^>\s?/.test(line)) {
      flushParagraph(paragraph);
      const body = [];
      while (i < lines.length && /^>\s?/.test(lines[i])) {
        body.push(lines[i].replace(/^>\s?/, ''));
        i += 1;
      }
      out.push(`<blockquote>${inline(body.join(' '))}</blockquote>`);
      continue;
    }

    // Table: header row followed by a separator row
    if (/\|/.test(line) && i + 1 < lines.length && /^\s*\|?[\s:-]+\|[\s:|-]*$/.test(lines[i + 1])) {
      flushParagraph(paragraph);
      const splitRow = (row) =>
        row
          .trim()
          .replace(/^\|/, '')
          .replace(/\|$/, '')
          .split('|')
          .map((c) => c.trim());
      const head = splitRow(line);
      i += 2;
      const rows = [];
      while (i < lines.length && /\|/.test(lines[i]) && lines[i].trim() !== '') {
        rows.push(splitRow(lines[i]));
        i += 1;
      }
      out.push('<table><thead><tr>');
      head.forEach((c) => out.push(`<th>${inline(c)}</th>`));
      out.push('</tr></thead><tbody>');
      rows.forEach((r) => {
        out.push('<tr>');
        r.forEach((c) => out.push(`<td>${inline(c)}</td>`));
        out.push('</tr>');
      });
      out.push('</tbody></table>');
      continue;
    }

    // Lists
    if (/^\s*[-*]\s+/.test(line) || /^\s*\d+\.\s+/.test(line)) {
      flushParagraph(paragraph);
      const ordered = /^\s*\d+\.\s+/.test(line);
      const items = [];
      while (
        i < lines.length &&
        (/^\s*[-*]\s+/.test(lines[i]) || /^\s*\d+\.\s+/.test(lines[i]))
      ) {
        items.push(lines[i].replace(/^\s*(?:[-*]|\d+\.)\s+/, ''));
        i += 1;
      }
      const tag = ordered ? 'ol' : 'ul';
      out.push(`<${tag}>`);
      items.forEach((it) => out.push(`<li>${inline(it)}</li>`));
      out.push(`</${tag}>`);
      continue;
    }

    // Raw HTML lines (the README uses <div align="center"> blocks)
    if (/^\s*<\/?[a-z][^>]*>\s*$/i.test(line)) {
      flushParagraph(paragraph);
      out.push(line.trim());
      i += 1;
      continue;
    }

    if (line.trim() === '') {
      flushParagraph(paragraph);
      i += 1;
      continue;
    }

    paragraph.push(line.trim());
    i += 1;
  }
  flushParagraph(paragraph);
  return out.join('\n');
}

const md = fs.readFileSync(path.join(ROOT, 'README.md'), 'utf8');
const body = render(md);

const html = `<!doctype html>
<html lang="ru"><head><meta charset="utf-8"><title>README preview</title>
<style>
  :root { color-scheme: light; }
  body { font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif;
         max-width: 980px; margin: 0 auto; padding: 40px 32px 80px; line-height: 1.6;
         color: #1f2328; background: #ffffff; }
  div[align="center"] { text-align: center; }
  h1 { font-size: 2em; border-bottom: 1px solid #d0d7de; padding-bottom: .3em; margin-top: 0; }
  h2 { font-size: 1.5em; border-bottom: 1px solid #d0d7de; padding-bottom: .3em; margin-top: 36px; }
  h3 { font-size: 1.2em; margin-top: 28px; }
  img { max-width: 100%; border-radius: 10px; border: 1px solid #d0d7de; margin: 10px 0; }
  a { color: #0969da; text-decoration: none; }
  code { background: #f6f8fa; padding: .15em .4em; border-radius: 6px; font-size: .88em;
         font-family: ui-monospace, SFMono-Regular, "SF Mono", Menlo, monospace; }
  pre { background: #f6f8fa; padding: 16px; border-radius: 8px; overflow-x: auto; }
  pre code { background: none; padding: 0; font-size: .84em; line-height: 1.45; }
  table { border-collapse: collapse; width: 100%; margin: 14px 0; display: table; }
  th, td { border: 1px solid #d0d7de; padding: 7px 12px; text-align: left; vertical-align: top; }
  th { background: #f6f8fa; font-weight: 600; }
  blockquote { border-left: 4px solid #d0d7de; margin: 16px 0; padding: 0 16px; color: #59636e; }
  hr { border: none; border-top: 1px solid #d0d7de; margin: 28px 0; }
  ul, ol { padding-left: 2em; }
  li { margin: .25em 0; }
  sub { color: #59636e; }
</style></head>
<body>${body}</body></html>`;

fs.writeFileSync(PREVIEW_HTML, html, 'utf8');
console.log(`preview html: ${PREVIEW_HTML} (${(html.length / 1024).toFixed(1)} KB)`);

const CHROME = [
  'C:/Program Files/Google/Chrome/Application/chrome.exe',
  'C:/Program Files (x86)/Google/Chrome/Application/chrome.exe',
].find((p) => fs.existsSync(p));

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

const server = spawn(
  process.execPath,
  [
    '-e',
    `const http=require('http'),fs=require('fs');` +
      `http.createServer((q,s)=>{const d=fs.readFileSync(${JSON.stringify(
        PREVIEW_HTML,
      )});s.writeHead(200,{'content-type':'text/html; charset=utf-8'});s.end(d)}).listen(${PORT},'127.0.0.1')`,
  ],
  { stdio: 'ignore' },
);

const chrome = spawn(
  CHROME,
  [
    '--headless=new',
    '--disable-gpu',
    '--hide-scrollbars',
    '--no-first-run',
    `--remote-debugging-port=9356`,
    `--user-data-dir=${path.join(process.env.TEMP ?? '/tmp', 'om-readme')}`,
    '--window-size=1000,1200',
    `http://127.0.0.1:${PORT}/`,
  ],
  { stdio: 'ignore' },
);

(async () => {
  try {
    await sleep(2500);
    const list = await (await fetch('http://127.0.0.1:9356/json/list')).json();
    const page = list.find((t) => t.type === 'page');
    const ws = new WebSocket(page.webSocketDebuggerUrl);
    let id = 0;
    const pending = new Map();
    ws.addEventListener('message', (e) => {
      const m = JSON.parse(e.data);
      if (pending.has(m.id)) {
        pending.get(m.id)(m);
        pending.delete(m.id);
      }
    });
    await new Promise((r) => ws.addEventListener('open', r, { once: true }));
    const send = (method, params = {}) =>
      new Promise((res) => {
        const i = ++id;
        pending.set(i, res);
        ws.send(JSON.stringify({ id: i, method, params }));
      });

    await send('Page.enable');
    await sleep(800); // let local images and fonts settle

    // Measure the real document, then capture the whole page.
    const metrics = await send('Page.getLayoutMetrics');
    const size = metrics.result.cssContentSize ?? metrics.result.contentSize;
    const height = Math.min(Math.ceil(size.height), 12000);
    const width = Math.ceil(size.width) || 1000;

    await send('Emulation.setDeviceMetricsOverride', {
      width,
      height,
      deviceScaleFactor: 1,
      mobile: false,
    });
    await sleep(600);

    const shot = await send('Page.captureScreenshot', {
      format: 'png',
      captureBeyondViewport: true,
      clip: { x: 0, y: 0, width, height, scale: 1 },
    });
    if (!shot?.result?.data) throw new Error('captureScreenshot returned no data');
    fs.writeFileSync(OUT_PNG, Buffer.from(shot.result.data, 'base64'));
    console.log(`screenshot: ${OUT_PNG} (${width}x${height})`);
  } catch (e) {
    console.error('capture failed:', e.message);
  } finally {
    chrome.kill();
    server.kill();
    process.exit(0);
  }
})();
