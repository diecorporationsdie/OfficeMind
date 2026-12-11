// SPDX-License-Identifier: AGPL-3.0-or-later
// OfficeMind — dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.

/**
 * Development-only static server for the built frontend.
 *
 * Serves `dist/` and injects a `window.__OFFICEMIND_BOOT__` payload pointing at a
 * running OfficeMind backend, so the real UI can be inspected in a browser when
 * the Tauri window is not available.
 *
 * Usage: node scripts/serve-dist.mjs [--api http://127.0.0.1:PORT] [--token TOKEN]
 */

import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';
import process from 'node:process';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const DIST = path.join(ROOT, 'dist');

const args = process.argv.slice(2);
const argValue = (flag, fallback) => {
  const i = args.indexOf(flag);
  return i >= 0 && args[i + 1] ? args[i + 1] : fallback;
};

const API = argValue('--api', '');
const TOKEN = argValue('--token', '');
const PORT = Number(argValue('--port', '45999'));

const MIME = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.json': 'application/json; charset=utf-8',
  '.woff2': 'font/woff2',
  '.woff': 'font/woff',
  '.svg': 'image/svg+xml',
  '.png': 'image/png',
  '.ico': 'image/x-icon',
};

const server = http.createServer((req, res) => {
  const urlPath = decodeURIComponent((req.url ?? '/').split('?')[0]);
  const relative = urlPath === '/' || urlPath === '' ? '/index.html' : urlPath;
  const file = path.join(DIST, relative);

  // Never escape dist/.
  if (!file.startsWith(DIST)) {
    res.writeHead(403);
    res.end('forbidden');
    return;
  }

  fs.readFile(file, (err, data) => {
    if (err) {
      res.writeHead(404, { 'content-type': 'text/plain; charset=utf-8' });
      res.end('not found');
      return;
    }

    if (path.extname(file) === '.html' && API && TOKEN) {
      const boot = JSON.stringify({ apiBase: API, token: TOKEN, version: '1.2.0' });
      const html = data
        .toString('utf8')
        .replace('<head>', `<head><script>window.__OFFICEMIND_BOOT__=${boot};</script>`);
      res.writeHead(200, { 'content-type': MIME['.html'] });
      res.end(html);
      return;
    }

    res.writeHead(200, { 'content-type': MIME[path.extname(file)] ?? 'application/octet-stream' });
    res.end(data);
  });
});

server.listen(PORT, '127.0.0.1', () => {
  console.log(`serving ${DIST} on http://127.0.0.1:${PORT}${API ? ` (api ${API})` : ''}`);
});
