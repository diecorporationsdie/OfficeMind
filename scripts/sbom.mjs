// SPDX-License-Identifier: AGPL-3.0-or-later
/**
 * OfficeMind SBOM generator (no external dependencies).
 *
 * Produces:
 *   - docs/sbom.cdx.json   CycloneDX 1.5 JSON SBOM (npm + cargo components)
 *   - THIRD_PARTY_NOTICES  human-readable list of third-party components
 *
 * Usage: node scripts/sbom.mjs
 */

import { execFileSync } from 'node:child_process';
import { randomUUID } from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import process from 'node:process';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');

const PRODUCT_NAME = 'officemind';
const PRODUCT_VERSION = '1.2.0';
const PRODUCT_LICENSE = 'AGPL-3.0-or-later';

const DUAL_LICENSE_NOTICE =
  'Public version — AGPLv3/GPLv3. Commercial use without copyleft obligations requires a commercial license.';

/** Common license strings -> SPDX identifiers. */
const SPDX_ALIASES = new Map(
  Object.entries({
    mit: 'MIT',
    'the mit license': 'MIT',
    'mit license': 'MIT',
    'mit/x11': 'MIT',
    'apache-2.0': 'Apache-2.0',
    'apache 2.0': 'Apache-2.0',
    'apache2': 'Apache-2.0',
    'apache-2': 'Apache-2.0',
    'the apache license, version 2.0': 'Apache-2.0',
    'apache license 2.0': 'Apache-2.0',
    'apache license, version 2.0': 'Apache-2.0',
    'apache-2.0 license': 'Apache-2.0',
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
    'cc0': 'CC0-1.0',
    unlicense: 'Unlicense',
    'the unlicense': 'Unlicense',
    zlib: 'Zlib',
    'zlib license': 'Zlib',
    'agpl-3.0-or-later': 'AGPL-3.0-or-later',
    'agpl-3.0': 'AGPL-3.0-or-later',
    'agplv3': 'AGPL-3.0-or-later',
    'gpl-3.0-or-later': 'GPL-3.0-or-later',
    'gpl-3.0': 'GPL-3.0-or-later',
    'gplv3': 'GPL-3.0-or-later',
    'lgpl-3.0-or-later': 'LGPL-3.0-or-later',
    'lgpl-3.0': 'LGPL-3.0-or-later',
    'unicode-3.0': 'Unicode-3.0',
    'unicode license v3': 'Unicode-3.0',
    'python-2.0': 'Python-2.0',
    'blueoak-1.0.0': 'BlueOak-1.0.0',
    'cc-by-4.0': 'CC-BY-4.0',
    'cc-by-3.0': 'CC-BY-3.0',
    'ofl-1.1': 'OFL-1.1',
    'sil open font license 1.1': 'OFL-1.1',
    'apache-2.0 with llvm-exception': 'Apache-2.0 WITH LLVM-exception',
    'bsl-1.0': 'BSL-1.0',
    'mit-0': 'MIT-0',
  }),
);

/** SPDX ids that this project is willing to emit as `license.id`. */
const KNOWN_SPDX = new Set([
  ...SPDX_ALIASES.values(),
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
  'GPL-3.0-or-later',
  'LGPL-3.0-or-later',
  'Unicode-3.0',
  'Python-2.0',
  'BlueOak-1.0.0',
  'CC-BY-4.0',
  'CC-BY-3.0',
  'OFL-1.1',
]);

/** Split a raw license expression into individual license terms. */
function splitExpression(raw) {
  return String(raw)
    .replace(/[()]/g, ' ')
    .split(/\s+(?:OR|AND)\s+|\s*\/\s*|\s*,\s*/i)
    .map((part) => part.trim())
    .filter(Boolean);
}

/** Normalize one license term to an SPDX id, or return null. */
function toSpdx(term) {
  const cleaned = term
    .replace(/^the\s+/i, '')
    .replace(/[.,;]+$/, '')
    .trim();
  if (!cleaned) return null;
  const direct = SPDX_ALIASES.get(cleaned.toLowerCase());
  if (direct) return direct;
  // Already a known SPDX id, e.g. "MIT", "Apache-2.0", "BSD-3-Clause".
  if (KNOWN_SPDX.has(cleaned)) return cleaned;
  return null;
}

/**
 * Build the CycloneDX `licenses` array for a raw license value.
 * Dual/triple expressions become multiple entries; unknown strings become
 * `{ license: { name: raw } }`.
 */
function buildLicenses(raw) {
  const value = raw == null ? '' : String(raw).trim();
  if (!value) return [{ license: { name: 'UNKNOWN' } }];

  const terms = splitExpression(value);
  if (terms.length === 0) return [{ license: { name: value } }];

  const ids = [];
  for (const term of terms) {
    const id = toSpdx(term);
    if (!id) return [{ license: { name: value } }];
    if (!ids.includes(id)) ids.push(id);
  }
  if (ids.length === 0) return [{ license: { name: value } }];
  return ids.map((id) => ({ license: { id } }));
}

/** Human-readable license string for THIRD_PARTY_NOTICES. */
function formatLicense(raw) {
  const value = raw == null ? '' : String(raw).trim();
  return value || 'UNKNOWN';
}

function readJson(file) {
  try {
    const text = fs.readFileSync(file, 'utf8').replace(/^\uFEFF/, '');
    return JSON.parse(text);
  } catch {
    return null;
  }
}

function readNpmPackage(name) {
  const pkgPath = path.join(ROOT, 'node_modules', ...name.split('/'), 'package.json');
  return readJson(pkgPath);
}

/** Collect npm components from package.json dependencies + devDependencies. */
function collectNpm() {
  const pkg = readJson(path.join(ROOT, 'package.json'));
  if (!pkg) {
    console.error('[sbom] WARN: package.json not found or unreadable; skipping npm components.');
    return [];
  }

  const declared = {
    ...(pkg.dependencies ?? {}),
    ...(pkg.devDependencies ?? {}),
  };
  const names = Object.keys(declared).sort();
  const components = [];
  let missing = 0;

  for (const name of names) {
    const installed = readNpmPackage(name);
    if (!installed) {
      missing += 1;
      console.error(`[sbom] WARN: node_modules/${name}/package.json not found; skipping.`);
      continue;
    }
    const version = installed.version || String(declared[name]).replace(/^[^\d]*/, '') || 'UNKNOWN';
    const license = installed.license ?? (Array.isArray(installed.licenses)
      ? installed.licenses.map((entry) => (typeof entry === 'string' ? entry : entry?.type)).filter(Boolean).join(' OR ')
      : undefined);
    components.push({
      type: 'library',
      name,
      version,
      purl: `pkg:npm/${name.startsWith('@') ? name.replace(/^@/, '%40') : name}@${version}`,
      licenses: buildLicenses(license),
      _licenseText: formatLicense(license),
    });
  }

  if (missing > 0) {
    console.error(`[sbom] WARN: ${missing} npm package(s) were not installed; SBOM is incomplete for npm.`);
  }
  return components;
}

/**
 * Run a command and return its stdout as a string.
 *
 * `execFileSync` with `stdio: 'pipe'` relies on OS pipes, which some sandboxed
 * environments deny (EPERM). Writing to a temp file descriptor instead works
 * everywhere and needs no shell.
 */
function captureStdout(command, args, options = {}) {
  const tmp = path.join(ROOT, 'node_modules', '.tmp', `sbom-${process.pid}-${Date.now()}.out`);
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

/** Collect Rust crate components via `cargo metadata`. */
function collectCargo() {
  const manifest = path.join(ROOT, 'src-tauri', 'Cargo.toml');
  if (!fs.existsSync(manifest)) {
    console.error('[sbom] WARN: src-tauri/Cargo.toml not found; emitting an empty Rust component list.');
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
    console.error(`[sbom] WARN: cargo metadata failed (${detail}); emitting an empty Rust component list.`);
    return [];
  }

  const workspaceIds = new Set(metadata.workspace_members ?? []);
  const seen = new Set();
  const components = [];

  for (const pkg of metadata.packages ?? []) {
    if (workspaceIds.has(pkg.id)) continue;
    const name = pkg.name;
    const version = pkg.version ?? 'UNKNOWN';
    const key = `${name}@${version}`;
    if (seen.has(key)) continue;
    seen.add(key);

    components.push({
      type: 'library',
      name,
      version,
      purl: `pkg:cargo/${name}@${version}`,
      licenses: buildLicenses(pkg.license),
      _licenseText: formatLicense(pkg.license),
    });
  }
  return components;
}

function stripInternal(component) {
  const { _licenseText, ...rest } = component;
  return rest;
}

function writeThirdPartyNotices(npmComponents, cargoComponents, timestamp) {
  const lines = [];
  lines.push(`OfficeMind ${PRODUCT_VERSION} — Third-Party Notices`);
  lines.push(DUAL_LICENSE_NOTICE);
  lines.push(`Generated: ${timestamp}`);
  lines.push('');

  const render = (title, list) => {
    lines.push(`## ${title}`);
    const sorted = [...list].sort((a, b) => a.name.localeCompare(b.name) || a.version.localeCompare(b.version));
    if (sorted.length === 0) {
      lines.push('(none)');
    } else {
      for (const component of sorted) {
        lines.push(`${component.name} ${component.version} — ${component._licenseText}`);
      }
    }
    lines.push('');
  };

  render('Rust crates', cargoComponents);
  render('npm packages', npmComponents);

  const body = lines.join('\n');
  fs.writeFileSync(path.join(ROOT, 'THIRD_PARTY_NOTICES'), body, 'utf8');
  return body.split('\n').length;
}

function main() {
  const timestamp = new Date().toISOString();
  const npmComponents = collectNpm();
  const cargoComponents = collectCargo();

  const components = [...npmComponents, ...cargoComponents].map(stripInternal);

  const bom = {
    bomFormat: 'CycloneDX',
    specVersion: '1.5',
    serialNumber: `urn:uuid:${randomUUID()}`,
    version: 1,
    metadata: {
      timestamp,
      component: {
        type: 'application',
        name: PRODUCT_NAME,
        version: PRODUCT_VERSION,
        licenses: [{ license: { id: PRODUCT_LICENSE } }],
      },
    },
    components,
  };

  const docsDir = path.join(ROOT, 'docs');
  fs.mkdirSync(docsDir, { recursive: true });
  const bomPath = path.join(docsDir, 'sbom.cdx.json');
  const bomText = `${JSON.stringify(bom, null, 2)}\n`;
  fs.writeFileSync(bomPath, bomText, 'utf8');

  const noticeLines = writeThirdPartyNotices(npmComponents, cargoComponents, timestamp);

  const bomLines = bomText.split('\n').length;
  console.log(
    `SBOM written: ${components.length} components (${npmComponents.length} npm, ${cargoComponents.length} rust) ` +
      `-> docs/sbom.cdx.json (${bomLines} lines), THIRD_PARTY_NOTICES (${noticeLines} lines)`,
  );
}

main();
