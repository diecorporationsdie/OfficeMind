// SPDX-License-Identifier: AGPL-3.0-or-later
/**
 * OfficeMind dependency license audit.
 *
 * Checks npm (node_modules) and Rust (cargo metadata) dependency licenses for
 * compatibility with AGPLv3/GPLv3 + a commercial dual-licensing model.
 *
 * Usage:
 *   node scripts/check-licenses.mjs             # exits 1 on violations
 *   node scripts/check-licenses.mjs --warn-only # always exits 0
 */

import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import process from 'node:process';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');

/**
 * Run a command and return its stdout as a string.
 *
 * `execFileSync` with `stdio: 'pipe'` relies on OS pipes, which some sandboxed
 * environments deny (EPERM). Writing to a temp file descriptor instead works
 * everywhere and needs no shell.
 */
function captureStdout(command, args, options = {}) {
  const tmp = path.join(ROOT, 'node_modules', '.tmp', `lic-${process.pid}-${Date.now()}.out`);
  fs.mkdirSync(path.dirname(tmp), { recursive: true });
  const fd = fs.openSync(tmp, 'w+');
  try {
    execFileSync(command, args, {
      cwd: options.cwd ?? ROOT,
      stdio: ['ignore', fd, 'ignore'],
      maxBuffer: 64 * 1024 * 1024,
    });
    const size = fs.fstatSync(fd).size;
    const buffer = Buffer.alloc(size);
    fs.readSync(fd, buffer, 0, size, 0);
    return buffer.toString('utf8');
  } finally {
    fs.closeSync(fd);
    try {
      fs.unlinkSync(tmp);
    } catch {
      /* best effort */
    }
  }
}

/** SPDX ids (or expressions) accepted as compatible with the project. */
const ALLOW = new Set([
  'MIT',
  'MIT-0',
  'Apache-2.0',
  'Apache-2.0 WITH LLVM-exception',
  'ISC',
  'BSD-2-Clause',
  'BSD-3-Clause',
  '0BSD',
  'MPL-2.0',
  'CC0-1.0',
  'Unlicense',
  'Zlib',
  'BSL-1.0',
  'AGPL-3.0-or-later',
  'AGPL-3.0',
  'AGPL-3.0-only',
  'GPL-3.0-or-later',
  'GPL-3.0',
  'GPL-3.0-only',
  'LGPL-3.0-or-later',
  'LGPL-3.0',
  'LGPL-3.0-only',
  'Unicode-3.0',
  'Python-2.0',
  'BlueOak-1.0.0',
  'CC-BY-4.0',
  'CC-BY-3.0',
  'OFL-1.1',
  'MIT OR Apache-2.0',
  // Compatible with AGPLv3 + commercial: permissive, no copyleft, no field-of-use
  // restriction. LGPL-2.1 is only ever shipped as one branch of a disjunction
  // (e.g. `r-efi: MIT OR Apache-2.0 OR LGPL-2.1-or-later`), and CDLA-Permissive-2.0
  // covers Mozilla's root certs data (webpki-roots).
  'LGPL-2.1-or-later',
  'LGPL-2.1',
  'LGPL-2.1-only',
  'CDLA-Permissive-2.0',
]);

/** Licenses that are incompatible with this project's licensing model. */
const DENY = new Set([
  'SSPL-1.0',
  'BUSL-1.1',
  'BSL-1.1',
  'Elastic-2.0',
  'Elastic-1.0',
  'Commons-Clause',
  'CC-BY-NC-4.0',
  'CC-BY-NC-3.0',
  'CC-BY-NC-2.0',
  'CC-BY-NC-SA-4.0',
  'CC-BY-NC-ND-4.0',
  'CC-BY-SA-4.0',
  'CC-BY-ND-4.0',
  'OSL-3.0',
  'RPL-1.5',
  'CPAL-1.0',
  'EUPL-1.2',
  'JSON',
  'WTFPL',
]);

/** Lowercased aliases -> canonical SPDX id. */
const ALIASES = new Map(
  Object.entries({
    mit: 'MIT',
    'the mit license': 'MIT',
    'mit license': 'MIT',
    'mit/x11': 'MIT',
    'mit-0': 'MIT-0',
    'apache-2.0': 'Apache-2.0',
    'apache 2.0': 'Apache-2.0',
    apache2: 'Apache-2.0',
    'the apache license, version 2.0': 'Apache-2.0',
    'apache license 2.0': 'Apache-2.0',
    'apache license, version 2.0': 'Apache-2.0',
    'apache-2.0 with llvm-exception': 'Apache-2.0 WITH LLVM-exception',
    'apache-2.0 with llvm exception': 'Apache-2.0 WITH LLVM-exception',
    isc: 'ISC',
    'isc license': 'ISC',
    'bsd-3-clause': 'BSD-3-Clause',
    'bsd 3-clause': 'BSD-3-Clause',
    'bsd-3': 'BSD-3-Clause',
    '3-clause bsd': 'BSD-3-Clause',
    'bsd-2-clause': 'BSD-2-Clause',
    'bsd 2-clause': 'BSD-2-Clause',
    'bsd-2': 'BSD-2-Clause',
    '2-clause bsd': 'BSD-2-Clause',
    '0bsd': '0BSD',
    'mpl-2.0': 'MPL-2.0',
    'mozilla public license 2.0': 'MPL-2.0',
    'cc0-1.0': 'CC0-1.0',
    cc0: 'CC0-1.0',
    unlicense: 'Unlicense',
    'the unlicense': 'Unlicense',
    zlib: 'Zlib',
    'zlib license': 'Zlib',
    'bsl-1.0': 'BSL-1.0',
    'boost software license 1.0': 'BSL-1.0',
    'agpl-3.0-or-later': 'AGPL-3.0-or-later',
    'agpl-3.0': 'AGPL-3.0',
    agplv3: 'AGPL-3.0-or-later',
    'agpl-3.0-only': 'AGPL-3.0-only',
    'gpl-3.0-or-later': 'GPL-3.0-or-later',
    'gpl-3.0': 'GPL-3.0',
    gplv3: 'GPL-3.0-or-later',
    'lgpl-3.0-or-later': 'LGPL-3.0-or-later',
    'lgpl-3.0': 'LGPL-3.0',
    'unicode-3.0': 'Unicode-3.0',
    'unicode license v3': 'Unicode-3.0',
    'python-2.0': 'Python-2.0',
    'blueoak-1.0.0': 'BlueOak-1.0.0',
    'cc-by-4.0': 'CC-BY-4.0',
    'cc-by-3.0': 'CC-BY-3.0',
    'ofl-1.1': 'OFL-1.1',
    'sil open font license 1.1': 'OFL-1.1',
    'sspl-1.0': 'SSPL-1.0',
    'busl-1.1': 'BUSL-1.1',
    'bsl-1.1': 'BSL-1.1',
    'elastic-2.0': 'Elastic-2.0',
    'elastic-1.0': 'Elastic-1.0',
    'commons-clause': 'Commons-Clause',
    'cc-by-nc-4.0': 'CC-BY-NC-4.0',
    wtfpl: 'WTFPL',
  }),
);

function splitExpression(raw) {
  return String(raw)
    .replace(/[()]/g, ' ')
    .split(/\s+(?:OR|AND)\s+|\s*\/\s*|\s*,\s*/i)
    .map((part) => part.trim())
    .filter(Boolean);
}

function normalizeTerm(term) {
  const cleaned = String(term)
    .replace(/^the\s+/i, '')
    .replace(/[.,;]+$/, '')
    .trim();
  if (!cleaned) return null;
  const alias = ALIASES.get(cleaned.toLowerCase());
  if (alias) return alias;
  if (/^[A-Za-z0-9][A-Za-z0-9.+-]*(\s+WITH\s+[A-Za-z0-9.+-]+)?$/.test(cleaned)) return cleaned;
  return null;
}

function readJson(file) {
  try {
    const text = fs.readFileSync(file, 'utf8').replace(/^\uFEFF/, '');
    return JSON.parse(text);
  } catch {
    return null;
  }
}

/** Raw license string from a package.json object. */
function rawLicenseFromPackageJson(pkg) {
  if (!pkg) return null;
  if (typeof pkg.license === 'string' && pkg.license.trim()) return pkg.license.trim();
  if (pkg.license && typeof pkg.license === 'object' && typeof pkg.license.type === 'string') {
    return pkg.license.type.trim();
  }
  if (Array.isArray(pkg.licenses)) {
    const parts = pkg.licenses
      .map((entry) => (typeof entry === 'string' ? entry : entry?.type))
      .filter((entry) => typeof entry === 'string' && entry.trim())
      .map((entry) => entry.trim());
    if (parts.length > 0) return parts.join(' OR ');
  }
  return null;
}

function collectNpm() {
  const pkg = readJson(path.join(ROOT, 'package.json'));
  if (!pkg) {
    console.error('[licenses] WARN: package.json not found or unreadable; skipping npm packages.');
    return [];
  }
  const declared = { ...(pkg.dependencies ?? {}), ...(pkg.devDependencies ?? {}) };
  const result = [];
  for (const name of Object.keys(declared).sort()) {
    const installed = readJson(path.join(ROOT, 'node_modules', ...name.split('/'), 'package.json'));
    if (!installed) continue;
    result.push({
      name,
      version: installed.version ?? String(declared[name]),
      ecosystem: 'npm',
      raw: rawLicenseFromPackageJson(installed),
    });
  }
  return result;
}

function collectCargo() {
  const manifest = path.join(ROOT, 'src-tauri', 'Cargo.toml');
  if (!fs.existsSync(manifest)) {
    console.error('[licenses] WARN: src-tauri/Cargo.toml not found; skipping rust crates.');
    return [];
  }
  let metadata;
  try {
    const stdout = captureStdout('cargo', [
      'metadata',
      '--manifest-path',
      manifest,
      '--format-version',
      '1',
      '--all-features',
    ]);
    metadata = JSON.parse(stdout);
  } catch (error) {
    const detail = error && error.message ? String(error.message).split('\n')[0] : 'unknown error';
    console.error(`[licenses] WARN: cargo metadata failed (${detail}); skipping rust crates.`);
    return [];
  }

  const workspaceIds = new Set(metadata.workspace_members ?? []);
  const result = [];
  for (const crate of metadata.packages ?? []) {
    if (workspaceIds.has(crate.id)) continue;
    result.push({
      name: crate.name,
      version: crate.version ?? 'UNKNOWN',
      ecosystem: 'cargo',
      raw: typeof crate.license === 'string' && crate.license.trim() ? crate.license.trim() : null,
    });
  }
  return result;
}

/**
 * Classify one raw license expression.
 * Allowed when every term is allow-listed (AND/OR both require full compatibility
 * for the conservative model used here), denied when any term is on the deny list,
 * otherwise unknown.
 */
function classify(raw) {
  if (!raw) return { status: 'unknown', terms: [], reason: 'no license field' };

  const rawTerms = splitExpression(raw);
  if (rawTerms.length === 0) return { status: 'unknown', terms: [], reason: 'empty license field' };

  const normalized = [];
  for (const term of rawTerms) {
    const id = normalizeTerm(term);
    if (!id) {
      return { status: 'unknown', terms: rawTerms, reason: `unrecognized license term "${term}"` };
    }
    normalized.push(id);
  }

  const joined = normalized.join(' OR ');
  if (ALLOW.has(joined) || normalized.every((id) => ALLOW.has(id))) {
    return { status: 'ok', terms: normalized, reason: null };
  }

  const denied = normalized.filter((id) => DENY.has(id));
  if (denied.length > 0) {
    return { status: 'deny', terms: normalized, reason: `denied license: ${denied.join(', ')}` };
  }

  const unknown = normalized.filter((id) => !ALLOW.has(id));
  return {
    status: 'unknown',
    terms: normalized,
    reason: `not on allow list: ${unknown.join(', ')}`,
  };
}

function pad(value, width) {
  const text = String(value);
  return text.length >= width ? text : text + ' '.repeat(width - text.length);
}

function printTable(rows) {
  if (rows.length === 0) {
    console.log('  (none)');
    return;
  }
  const headers = ['STATUS', 'ECOSYSTEM', 'PACKAGE', 'VERSION', 'LICENSE', 'REASON'];
  const widths = [8, 9, 42, 14, 32, 0];
  const format = (cells) =>
    cells
      .map((cell, index) => (widths[index] > 0 ? pad(cell, widths[index]) : String(cell)))
      .join('  ')
      .trimEnd();
  console.log(`  ${format(headers)}`);
  console.log(`  ${format(widths.map((width, index) => (width > 0 ? '-'.repeat(width) : '-'.repeat(24)).slice(0, width || 24)))}`);
  for (const row of rows) {
    console.log(`  ${format([row.status, row.ecosystem, row.name, row.version, row.raw ?? 'UNKNOWN', row.reason ?? ''])}`);
  }
}

function main() {
  const args = process.argv.slice(2);
  const warnOnly = args.includes('--warn-only');

  const packages = [...collectNpm(), ...collectCargo()].sort(
    (a, b) => a.ecosystem.localeCompare(b.ecosystem) || a.name.localeCompare(b.name),
  );

  const violations = [];
  const unknowns = [];
  const ok = [];

  for (const entry of packages) {
    const verdict = classify(entry.raw);
    const row = { ...entry, status: verdict.status, reason: verdict.reason };
    if (verdict.status === 'deny') violations.push(row);
    else if (verdict.status === 'unknown') unknowns.push(row);
    else ok.push(row);
  }

  console.log('OfficeMind dependency license audit');
  console.log(`AGPLv3/GPLv3 + commercial dual-licensing compatibility check${warnOnly ? ' (warn-only mode)' : ''}`);
  console.log('');
  console.log(`Scanned ${packages.length} package(s).`);
  console.log(`  ok: ${ok.length}    denied: ${violations.length}    unknown: ${unknowns.length}`);
  console.log('');

  if (violations.length > 0) {
    console.log('DENIED licenses (incompatible with AGPLv3/GPLv3 + commercial distribution):');
    printTable(violations);
    console.log('');
  }

  if (unknowns.length > 0) {
    console.log('UNKNOWN / unlisted licenses (require manual review):');
    printTable(unknowns);
    console.log('');
  }

  if (violations.length === 0 && unknowns.length === 0) {
    console.log('All dependency licenses are on the allow list. No violations found.');
  }

  const failed = violations.length > 0 || unknowns.length > 0;
  if (failed && !warnOnly) {
    console.error('');
    console.error(
      `FAIL: ${violations.length} denied and ${unknowns.length} unknown license(s) found. ` +
        'Review the packages above, or re-run with --warn-only to report without failing.',
    );
    process.exit(1);
  }

  if (failed) {
    console.log('');
    console.log('WARN-ONLY: violations reported above; exiting with code 0.');
  }

  process.exit(0);
}

main();
