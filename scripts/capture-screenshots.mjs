// SPDX-License-Identifier: AGPL-3.0-or-later
// OfficeMind — dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.

/**
 * Documentation screenshot capture.
 *
 * Drives headless Chrome over the DevTools protocol to capture the demo UI at the
 * application's real window size (1440×920). Used to regenerate `docs/screenshots/`.
 *
 * Usage:
 *   node scripts/capture-screenshots.mjs [baseUrl] [outDir]
 *
 * Requires a running demo server, e.g.:
 *   node scripts/serve-dist.mjs --port 46003
 */

import { spawn } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import process from 'node:process';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const BASE = process.argv[2] ?? 'http://127.0.0.1:46003';
const OUT = process.argv[3] ?? path.join(ROOT, 'docs', 'screenshots');
const PORT = 9333;
const WIDTH = 1440;
const HEIGHT = 920;

const CHROME_CANDIDATES = [
  'C:/Program Files/Google/Chrome/Application/chrome.exe',
  'C:/Program Files (x86)/Google/Chrome/Application/chrome.exe',
  `${process.env.LOCALAPPDATA}/Google/Chrome/Application/chrome.exe`,
  'C:/Program Files/Microsoft/Edge/Application/msedge.exe',
  'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe',
];

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

function findChrome() {
  const found = CHROME_CANDIDATES.find((p) => p && fs.existsSync(p));
  if (!found) throw new Error('Chrome/Edge not found');
  return found;
}

/** Minimal CDP client over a raw WebSocket (no dependencies). */
class Cdp {
  constructor(ws) {
    this.ws = ws;
    this.id = 0;
    this.pending = new Map();
    ws.addEventListener('message', (ev) => {
      const msg = JSON.parse(ev.data);
      if (msg.id && this.pending.has(msg.id)) {
        const { resolve, reject } = this.pending.get(msg.id);
        this.pending.delete(msg.id);
        if (msg.error) reject(new Error(JSON.stringify(msg.error)));
        else resolve(msg.result);
      }
    });
  }

  send(method, params = {}) {
    const id = ++this.id;
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject });
      this.ws.send(JSON.stringify({ id, method, params }));
    });
  }

  async eval(expression) {
    const res = await this.send('Runtime.evaluate', {
      expression,
      returnByValue: true,
      awaitPromise: true,
    });
    if (res.exceptionDetails) {
      throw new Error(res.exceptionDetails.text ?? 'evaluation failed');
    }
    return res.result.value;
  }

  async screenshot(file) {
    const res = await this.send('Page.captureScreenshot', { format: 'png' });
    fs.writeFileSync(file, Buffer.from(res.data, 'base64'));
    return fs.statSync(file).size;
  }
}

async function connect() {
  for (let i = 0; i < 40; i += 1) {
    try {
      const list = await (await fetch(`http://127.0.0.1:${PORT}/json/list`)).json();
      const page = list.find((t) => t.type === 'page');
      if (page?.webSocketDebuggerUrl) {
        const ws = new WebSocket(page.webSocketDebuggerUrl);
        await new Promise((resolve, reject) => {
          ws.addEventListener('open', resolve, { once: true });
          ws.addEventListener('error', reject, { once: true });
        });
        return new Cdp(ws);
      }
    } catch {
      /* not ready yet */
    }
    await sleep(250);
  }
  throw new Error('could not connect to the browser');
}

async function main() {
  fs.mkdirSync(OUT, { recursive: true });
  const chrome = spawn(
    findChrome(),
    [
      '--headless=new',
      '--disable-gpu',
      '--hide-scrollbars',
      '--no-first-run',
      '--no-default-browser-check',
      `--remote-debugging-port=${PORT}`,
      `--user-data-dir=${path.join(process.env.TEMP ?? '/tmp', 'om-cdp-shots')}`,
      `--window-size=${WIDTH},${HEIGHT}`,
      BASE,
    ],
    { stdio: 'ignore' },
  );

  let cdp;
  try {
    cdp = await connect();
    await cdp.send('Page.enable');
    await cdp.send('Runtime.enable');
    await sleep(2500); // let React boot and fetch the demo data

    // --- 1. Offices hub ---
    let size = await cdp.screenshot(path.join(OUT, 'hub.png'));
    console.log(`hub.png            ${size} bytes`);

    // --- 2. Office workspace (director core + desks) ---
    // Match case-insensitively: the card's counters are uppercased by CSS only,
    // so `textContent` still contains lowercase Russian text.
    const clickedOffice = await cdp.eval(`
      (() => {
        const btns = [...document.querySelectorAll('button')];
        const target = btns.find((b) => {
          const t = (b.textContent || '').toLowerCase();
          return t.includes('офис продаж') && t.includes('директор');
        });
        if (!target) return 'not-found';
        target.click();
        return 'clicked';
      })()
    `);
    if (clickedOffice !== 'clicked') throw new Error(`office card not found: ${clickedOffice}`);
    await sleep(1800);
    size = await cdp.screenshot(path.join(OUT, 'office.png'));
    console.log(`office.png         ${size} bytes`);

    // --- 3. CRM list + merged client card ---
    await cdp.eval(`
      (() => {
        const crm = [...document.querySelectorAll('button')].find(
          (b) => (b.textContent || '').trim() === 'CRM'
        );
        if (crm) crm.click();
        return Boolean(crm);
      })()
    `);
    await sleep(1800);
    const clickedClient = await cdp.eval(`
      (() => {
        const row = [...document.querySelectorAll('button')].find(
          (b) => (b.textContent || '').includes('Анна Ковалёва')
        );
        if (!row) return 'not-found';
        row.click();
        return 'clicked';
      })()
    `);
    if (clickedClient !== 'clicked') throw new Error(`client row not found: ${clickedClient}`);
    await sleep(1800);
    size = await cdp.screenshot(path.join(OUT, 'crm.png'));
    console.log(`crm.png            ${size} bytes`);

    // --- 4. Reply composer open with a typed draft ---
    const openedComposer = await cdp.eval(`
      (() => {
        const reply = [...document.querySelectorAll('button')].find((b) =>
          (b.textContent || '').includes('Ответить')
        );
        if (!reply) return 'not-found';
        reply.click();
        return 'clicked';
      })()
    `);
    if (openedComposer !== 'clicked') throw new Error('reply button not found');
    await sleep(1500);
    await cdp.eval(`
      (() => {
        const ta = document.querySelector('textarea');
        if (!ta) return false;
        const setter = Object.getOwnPropertyDescriptor(
          window.HTMLTextAreaElement.prototype,
          'value'
        ).set;
        setter.call(
          ta,
          'Здравствуйте, Анна! Берём сайт в работу — пришлю смету сегодня до 18:00.'
        );
        ta.dispatchEvent(new Event('input', { bubbles: true }));
        return true;
      })()
    `);
    await sleep(900);
    size = await cdp.screenshot(path.join(OUT, 'composer.png'));
    console.log(`composer.png       ${size} bytes`);
  } finally {
    chrome.kill();
  }
}

main().catch((e) => {
  console.error(e);
  process.exit(1);
});
