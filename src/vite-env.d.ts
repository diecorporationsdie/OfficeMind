/// <reference types="vite/client" />

// SPDX-License-Identifier: AGPL-3.0-or-later
// OfficeMind — dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.

interface ImportMetaEnv {
  /** "1" builds the frontend in static demo mode (GitHub Pages). */
  readonly VITE_DEMO?: string;
  readonly MODE?: string;
  readonly BASE_URL?: string;
}

interface ImportMeta {
  readonly env: ImportMetaEnv;
}
