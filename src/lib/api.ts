// SPDX-License-Identifier: AGPL-3.0-or-later
// OfficeMind — dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.

/**
 * Thin API client for the local Axum server.
 *
 * The base URL and launch token arrive through `window.__OFFICEMIND_BOOT__`
 * (injected by src-tauri/src/main.rs) or through the Tauri `boot_info` command.
 */

import type {
  AiLogEntry,
  AppSettings,
  Application,
  Bootstrap,
  Channel,
  ClientDetail,
  ClientFilter,
  ClientListResponse,
  ClientSort,
  Desk,
  Director,
  DirectorEvent,
  DirectorReport,
  InboxItem,
  InputKind,
  Office,
  OfficeSummary,
  OfficesOverview,
  ReplyContextInfo,
  SendOutcome,
  StorageInfo,
  SyncState,
  UiEvent,
} from "./types";
import { demoApi } from "./demo";

declare global {
  interface Window {
    __OFFICEMIND_BOOT__?: { apiBase: string; token: string; version: string };
  }
}

let apiBase = "";
let token = "";
let ready: Promise<void> | null = null;
/** True when running against the in-memory demo backend (GitHub Pages, previews). */
let demoMode = false;

/**
 * Decide whether to use the real backend or the static demo.
 *
 * Demo mode is opt-in and never shadows a working backend:
 *  - `?demo` / `?demo=1` in the URL, or
 *  - the build was made with `VITE_DEMO=1` (the GitHub Pages workflow does this),
 *  - AND there is no `window.__OFFICEMIND_BOOT__` payload from the Tauri shell.
 */
function wantsDemo(): boolean {
  if (typeof window === "undefined") return false;
  const injected = window.__OFFICEMIND_BOOT__;
  if (injected?.apiBase && injected?.token) return false;
  const params = new URLSearchParams(window.location.search);
  if (params.has("demo")) return true;
  const flagged = import.meta.env.VITE_DEMO === "1" || import.meta.env.VITE_DEMO === "true";
  return Boolean(flagged);
}

async function readBoot(): Promise<{ apiBase: string; token: string }> {
  const injected = window.__OFFICEMIND_BOOT__;
  if (injected?.apiBase && injected?.token) {
    return { apiBase: injected.apiBase, token: injected.token };
  }
  // Fallback: ask the Tauri shell over IPC.
  try {
    const { invoke } = await import("@tauri-apps/api/core");
    const info = await invoke<{ apiBase: string; token: string }>("boot_info");
    if (info?.apiBase && info?.token) return info;
  } catch {
    // Running in a plain browser (vite dev without Tauri) — fall through.
  }
  throw new Error(
    "OfficeMind API не инициализирован: не удалось получить адрес локального сервера",
  );
}

export function initApi(): Promise<void> {
  if (!ready) {
    ready = (async () => {
      if (wantsDemo()) {
        demoMode = true;
        apiBase = "demo";
        token = "demo";
        return;
      }
      const info = await readBoot();
      apiBase = info.apiBase.replace(/\/$/, "");
      token = info.token;
    })();
  }
  return ready;
}

/** True when the app is running against the static demo backend. */
export function isDemoMode(): boolean {
  return demoMode;
}

/** Shape returned by the office/desk "run" endpoints. */
export interface RunResult {
  scanned: number;
  new_count: number;
  archive_count: number;
  duplicates: number;
  errors: string[];
}

export class ApiError extends Error {  readonly status: number;
  readonly code: string;

  constructor(message: string, status: number, code: string) {
    super(message);
    this.name = "ApiError";
    this.status = status;
    this.code = code;
  }
}

async function request<T>(
  path: string,
  init: RequestInit = {},
): Promise<T> {
  await initApi();
  const headers = new Headers(init.headers);
  headers.set("x-officemind-token", token);
  if (init.body && !headers.has("content-type")) {
    headers.set("content-type", "application/json");
  }

  let response: Response;
  try {
    response = await fetch(`${apiBase}${path}`, { ...init, headers });
  } catch (e) {
    throw new ApiError(
      `Локальный API недоступен: ${e instanceof Error ? e.message : String(e)}`,
      0,
      "network",
    );
  }

  if (!response.ok) {
    let message = `HTTP ${response.status}`;
    let code = "http_error";
    try {
      const body = (await response.json()) as { error?: string; code?: string };
      if (body?.error) message = body.error;
      if (body?.code) code = body.code;
    } catch {
      // Non-JSON error body.
    }
    throw new ApiError(message, response.status, code);
  }

  if (response.status === 204) return undefined as T;
  const text = await response.text();
  return (text ? JSON.parse(text) : undefined) as T;
}

const get = <T>(path: string) => request<T>(path);
const post = <T>(path: string, body?: unknown) =>
  request<T>(path, { method: "POST", body: body === undefined ? undefined : JSON.stringify(body) });
const put = <T>(path: string, body?: unknown) =>
  request<T>(path, { method: "PUT", body: body === undefined ? undefined : JSON.stringify(body) });
const patch = <T>(path: string, body?: unknown) =>
  request<T>(path, { method: "PATCH", body: JSON.stringify(body) });
const del = <T>(path: string, body?: unknown) =>
  request<T>(path, { method: "DELETE", body: body === undefined ? undefined : JSON.stringify(body) });

function qs(params: Record<string, string | number | undefined>): string {
  const search = new URLSearchParams();
  for (const [k, v] of Object.entries(params)) {
    if (v !== undefined && v !== "") search.set(k, String(v));
  }
  const s = search.toString();
  return s ? `?${s}` : "";
}

const realApi = {
  // --- meta ---
  bootstrap: () => get<Bootstrap>("/api/bootstrap"),

  // --- offices / director / desks ---
  listOffices: () => get<OfficeSummary[]>("/api/offices"),
  officesOverview: () => get<OfficesOverview>("/api/offices/overview"),
  getOffice: (id: string) => get<Office>(`/api/offices/${id}`),
  createOffice: (body: { name: string; description?: string; color?: string }) =>
    post<Office>("/api/offices", body),
  patchOffice: (
    id: string,
    body: {
      name?: string;
      description?: string;
      color?: string;
      status?: string;
      auto_merge?: boolean;
    },
  ) => patch<Office>(`/api/offices/${id}`, body),
  deleteOffice: (id: string) => del<{ ok: boolean }>(`/api/offices/${id}`),
  officeEvents: (id: string, limit = 50) =>
    get<DirectorEvent[]>(`/api/offices/${id}/events${qs({ limit })}`),
  runOffice: (id: string) => post<RunResult>(`/api/offices/${id}/run`),
  getDirector: (officeId: string) => get<Director>(`/api/offices/${officeId}/director`),
  patchDirector: (
    officeId: string,
    body: {
      name?: string;
      merge_strategy?: string;
      dedupe_enabled?: boolean;
      crm_autocreate?: boolean;
      instructions?: string;
    },
  ) => patch<Director>(`/api/offices/${officeId}/director`, body),
  directorReport: (officeId: string) =>
    get<DirectorReport>(`/api/offices/${officeId}/director/report`),

  listDesks: (officeId: string) => get<Desk[]>(`/api/offices/${officeId}/desks`),
  createDesk: (
    officeId: string,
    body: {
      name: string;
      channel_id?: string;
      task?: string;
      input_kinds?: InputKind[];
      output_schema?: Record<string, unknown>;
    },
  ) => post<Desk>(`/api/offices/${officeId}/desks`, body),
  getDesk: (id: string) => get<Desk>(`/api/desks/${id}`),
  patchDesk: (
    id: string,
    body: {
      name?: string;
      task?: string;
      channel_id?: string;
      input_kinds?: InputKind[];
      output_schema?: Record<string, unknown>;
      status?: string;
    },
  ) => patch<Desk>(`/api/desks/${id}`, body),
  deleteDesk: (id: string) => del<{ ok: boolean }>(`/api/desks/${id}`),
  runDesk: (id: string) => post<RunResult>(`/api/desks/${id}/run`),

  previewDesk: (id: string) => get<Record<string, unknown>>(`/api/desks/${id}/preview`),

  // --- settings ---
  getSettings: () =>
    get<{ settings: AppSettings; ai_enabled: boolean; ai_key_masked: string | null }>(
      "/api/settings",
    ),
  putSettings: (settings: AppSettings) =>
    put<{ ok: boolean; settings: AppSettings }>("/api/settings", settings),
  setAiKey: (key: string) =>
    put<{ ok: boolean; ai_enabled: boolean; masked: string }>("/api/settings/ai-key", { key }),
  deleteAiKey: () => del<{ ok: boolean; ai_enabled: boolean }>("/api/settings/ai-key"),
  testAiKey: (key?: string) =>
    post<{ ok: boolean; model?: string; reply?: string; error?: string }>(
      "/api/settings/ai-key/test",
      key ? { key } : undefined,
    ),
  storageInfo: () => get<StorageInfo>("/api/settings/storage"),
  clearCache: () => del<{ ok: boolean }>("/api/settings/cache"),
  eraseAll: () => del<{ ok: boolean }>("/api/settings/erase"),

  // --- channels ---
  listChannels: () => get<Channel[]>("/api/channels"),
  createChannel: (body: {
    channel_type: string;
    display_name: string;
    handle?: string;
    account_file?: string;
    login?: string;
    password?: string;
    token?: string;
    api_id?: string;
    api_hash?: string;
    phone?: string;
  }) => post<Channel>("/api/channels", body),
  patchChannel: (id: string, body: { display_name?: string; is_active?: boolean }) =>
    patch<Channel>(`/api/channels/${id}`, body),
  deleteChannel: (id: string) => del<{ ok: boolean }>(`/api/channels/${id}`),
  checkChannel: (id: string) =>
    post<{ ok: boolean; online: boolean; error?: string }>(`/api/channels/${id}/check`),
  syncChannel: (id: string) =>
    post<{ scanned: number; new_count: number; archive_count: number; duplicates: number }>(
      `/api/channels/${id}/sync`,
    ),
  importChannelFiles: (id: string, files: string[]) =>
    post<{ ok: boolean; imported: { file: string; ok: boolean; error?: string }[] }>(
      `/api/channels/${id}/import`,
      { files },
    ),
  channelFolder: (id: string) =>
    post<{ path: string; exists: boolean }>(`/api/channels/${id}/folder`),

  // --- sync ---
  syncStates: () => get<SyncState[]>("/api/sync/state"),
  shiftBaseline: (channel_id?: string) =>
    post<{ ok: boolean; shifted: number }>("/api/sync/shift-baseline", { channel_id }),
  reprocessWithAi: () =>
    post<{ ok: boolean; updated: number; failed: number }>("/api/sync/reprocess"),
  scanAll: () =>
    post<{ scanned: number; new_count: number; archive_count: number; errors: string[] }>(
      "/api/sync/scan",
    ),

  // --- CRM ---
  listClients: (params: {
    filter?: ClientFilter;
    q?: string;
    sort?: ClientSort;
    limit?: number;
    offset?: number;
  }) => get<ClientListResponse>(`/api/clients${qs(params)}`),
  getClient: (id: string) => get<ClientDetail>(`/api/clients/${id}`),
  patchClient: (id: string, body: Record<string, unknown>) =>
    patch<unknown>(`/api/clients/${id}`, body),
  markClientSeen: (id: string) => post<{ ok: boolean }>(`/api/clients/${id}/seen`),
  mergeClients: (targetId: string, sourceClientId: string) =>
    post<{ ok: boolean; client_id: string; channels: string[] }>(`/api/clients/${targetId}/merge`, {
      source_client_id: sourceClientId,
    }),

  // --- applications ---
  getApplication: (id: string) => get<Application>(`/api/applications/${id}`),
  patchApplication: (
    id: string,
    body: { status?: string; urgency?: string; category?: string },
  ) => patch<Application>(`/api/applications/${id}`, body),
  setNovelty: (id: string, kind: "new" | "historical") =>
    post<Application>(`/api/applications/${id}/novelty`, { kind }),
  applicationSources: (id: string) => get<unknown[]>(`/api/applications/${id}/sources`),
  applicationAiLog: (id: string) => get<AiLogEntry[]>(`/api/applications/${id}/ai-log`),
  replyContext: (id: string) => get<ReplyContextInfo>(`/api/applications/${id}/reply-context`),
  suggestReply: (id: string) => post<{ ok: boolean; draft: string }>(`/api/applications/${id}/suggest-reply`),

  // --- drafts ---
  saveDraft: (body: {
    application_id: string;
    channel_type: string;
    account_ref: string;
    body: string;
  }) => put<{ ok: boolean; updated_at: string }>("/api/drafts", body),
  deleteDraft: (body: {
    application_id: string;
    channel_type: string;
    account_ref: string;
    body: string;
  }) => del<{ ok: boolean }>("/api/drafts", body),

  // --- outbound ---
  sendReply: (body: {
    application_id: string;
    body: string;
    attachments?: unknown;
    override_channel?: string;
  }) => post<SendOutcome>("/api/outbound/send", body),
  retryReply: (messageId: string) => post<SendOutcome>(`/api/outbound/${messageId}/retry`),

  // --- inbox ---
  listInbox: () => get<InboxItem[]>("/api/inbox"),
  promoteInbox: (rawMessageId: string) =>
    post<{ ok: boolean; application_id: string; client_id: string }>("/api/inbox/promote", {
      raw_message_id: rawMessageId,
    }),

  // --- export ---
  exportCrm: async (format: "json" | "csv"): Promise<string> => {
    await initApi();
    const response = await fetch(
      `${apiBase}/api/settings/export${qs({ filter: "all", sort: format })}`,
      { headers: { "x-officemind-token": token } },
    );
    if (!response.ok) throw new ApiError("Не удалось выгрузить CRM", response.status, "export");
    return response.text();
  },
};

/**
 * The public client. Each call dispatches to the in-memory demo backend when demo
 * mode is on, and to the local Axum server otherwise. Both objects expose the same
 * method names, so call sites stay identical in the desktop app and on the web demo.
 */
export const api = new Proxy({} as typeof realApi, {
  get(_target, prop: string) {
    const invoke = async (...args: unknown[]) => {
      await initApi();
      if (demoMode) {
        const demoFn = (demoApi as Record<string, unknown>)[prop];
        if (typeof demoFn === "function") {
          return (demoFn as (...a: unknown[]) => unknown)(...args);
        }
      }
      const realFn = (realApi as Record<string, unknown>)[prop];
      if (typeof realFn !== "function") {
        throw new ApiError(`Неизвестный метод API: ${prop}`, 0, "unknown_method");
      }
      return (realFn as (...a: unknown[]) => unknown)(...args);
    };
    return invoke;
  },
});

/**
 * Subscribe to the realtime WebSocket. Returns a disposer.
 * Reconnects with a small backoff, so a sleeping laptop recovers on wake.
 *
 * In demo mode there is no socket: we report "connected" once so the UI shows a
 * live indicator, and never retry.
 */
export function subscribeEvents(
  onEvent: (event: UiEvent) => void,
  onStatus?: (connected: boolean) => void,
): () => void {
  let socket: WebSocket | null = null;
  let closed = false;
  let retry = 0;
  let timer: number | undefined;

  const connect = async () => {
    if (closed) return;
    try {
      await initApi();
    } catch {
      scheduleRetry();
      return;
    }

    if (demoMode) {
      onStatus?.(true);
      onEvent({ type: "hello", ai_enabled: false, version: "1.2.0-demo" });
      return;
    }

    const url = `${apiBase.replace(/^http/, "ws")}/api/ws?token=${encodeURIComponent(token)}`;
    try {
      socket = new WebSocket(url);
    } catch {
      scheduleRetry();
      return;
    }

    socket.onopen = () => {
      retry = 0;
      onStatus?.(true);
    };
    socket.onmessage = (ev) => {
      try {
        onEvent(JSON.parse(ev.data as string) as UiEvent);
      } catch {
        // Ignore malformed frames.
      }
    };
    socket.onclose = () => {
      onStatus?.(false);
      socket = null;
      scheduleRetry();
    };
    socket.onerror = () => {
      socket?.close();
    };
  };

  const scheduleRetry = () => {
    if (closed) return;
    retry = Math.min(retry + 1, 8);
    timer = window.setTimeout(connect, Math.min(500 * 2 ** retry, 15000));
  };

  void connect();

  return () => {
    closed = true;
    if (timer) window.clearTimeout(timer);
    socket?.close();
  };
}
