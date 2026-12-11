// SPDX-License-Identifier: AGPL-3.0-or-later
// OfficeMind — dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.

import { create } from "zustand";
import { api, subscribeEvents } from "@/lib/api";
import type {
  AppSettings,
  Application,
  Bootstrap,
  Channel,
  Client,
  ClientDetail,
  ClientFilter,
  ClientSort,
  GlobalStats,
  InboxItem,
  SyncState,
  UiEvent,
} from "@/lib/types";

export interface Toast {
  id: string;
  kind: "new" | "sent" | "error" | "merged" | "info" | "archive";
  title: string;
  detail?: string;
  actionLabel?: string;
  onAction?: () => void;
}

interface AppStore {
  // --- boot ---
  booted: boolean;
  bootError: string | null;
  version: string;
  accountsDir: string;
  dbPath: string;
  authors: Bootstrap["authors"] | null;
  connected: boolean;

  // --- mode ---
  aiEnabled: boolean;
  aiKeyMasked: string | null;
  settings: AppSettings | null;

  // --- data ---
  stats: GlobalStats;
  channels: Channel[];
  syncStates: SyncState[];
  clients: Client[];
  clientsTotal: number;
  inbox: InboxItem[];

  // --- selection ---
  selectedClientId: string | null;
  clientDetail: ClientDetail | null;
  loadingDetail: boolean;
  activeApplicationId: string | null;

  // --- list controls ---
  filter: ClientFilter;
  sort: ClientSort;
  query: string;
  archiveExpanded: boolean;

  // --- ui ---
  toasts: Toast[];
  settingsOpen: boolean;
  settingsSection: string;
  authorsOpen: boolean;
  composerOpenFor: string | null;
  lastScanAt: string | null;
  scanning: boolean;

  // --- actions ---
  bootstrap: () => Promise<void>;
  refreshStats: () => Promise<void>;
  refreshChannels: () => Promise<void>;
  refreshSyncStates: () => Promise<void>;
  refreshInbox: () => Promise<void>;
  loadClients: (opts?: { reset?: boolean }) => Promise<void>;
  selectClient: (id: string | null) => Promise<void>;
  reloadClient: () => Promise<void>;
  setFilter: (f: ClientFilter) => void;
  setSort: (s: ClientSort) => void;
  setQuery: (q: string) => void;
  toggleArchive: () => void;
  openSettings: (section?: string) => void;
  closeSettings: () => void;
  openAuthors: () => void;
  closeAuthors: () => void;
  openComposer: (applicationId: string | null) => void;
  pushToast: (t: Omit<Toast, "id">) => void;
  dismissToast: (id: string) => void;
  setAiState: (enabled: boolean, masked?: string | null) => void;
  applySettings: (s: AppSettings) => void;
  scanAll: () => Promise<void>;
  syncChannel: (id: string) => Promise<void>;
  updateApplication: (app: Application) => void;
  startRealtime: () => () => void;
}

const emptyStats: GlobalStats = {
  clients: 0,
  applications: 0,
  new_count: 0,
  archive_count: 0,
  unseen_count: 0,
  merged_clients: 0,
  drafts: 0,
  channels: 0,
};

let toastSeq = 0;
let stopRealtime: (() => void) | null = null;

export const useAppStore = create<AppStore>((set, get) => ({
  booted: false,
  bootError: null,
  version: "1.2.0",
  accountsDir: "",
  dbPath: "",
  authors: null,
  connected: false,

  aiEnabled: false,
  aiKeyMasked: null,
  settings: null,

  stats: emptyStats,
  channels: [],
  syncStates: [],
  clients: [],
  clientsTotal: 0,
  inbox: [],

  selectedClientId: null,
  clientDetail: null,
  loadingDetail: false,
  activeApplicationId: null,

  filter: "all_new",
  sort: "activity",
  query: "",
  archiveExpanded: false,

  toasts: [],
  settingsOpen: false,
  settingsSection: "ai",
  authorsOpen: false,
  composerOpenFor: null,
  lastScanAt: null,
  scanning: false,

  async bootstrap() {
    try {
      const boot = await api.bootstrap();
      set({
        booted: true,
        bootError: null,
        version: boot.version,
        accountsDir: boot.accounts_dir,
        dbPath: boot.db_path,
        authors: boot.authors,
        aiEnabled: boot.ai_enabled,
        aiKeyMasked: boot.ai_key_masked,
        settings: boot.settings,
        stats: boot.stats,
        channels: boot.channels,
        syncStates: boot.sync_states,
      });
      await get().loadClients({ reset: true });
    } catch (e) {
      set({
        booted: true,
        bootError: e instanceof Error ? e.message : String(e),
      });
    }
  },

  async refreshStats() {
    try {
      const stats = await api.listClients({ filter: "all", limit: 1 });
      const channels = await api.listChannels();
      const syncStates = await api.syncStates();
      set({
        channels,
        syncStates,
        stats: { ...get().stats, clients: stats.total },
      });
    } catch {
      // Keep the previous numbers rather than blanking the UI.
    }
  },

  async refreshChannels() {
    try {
      const channels = await api.listChannels();
      const syncStates = await api.syncStates();
      set({ channels, syncStates });
    } catch {
      /* ignore */
    }
  },

  async refreshSyncStates() {
    try {
      set({ syncStates: await api.syncStates() });
    } catch {
      /* ignore */
    }
  },

  async refreshInbox() {
    try {
      set({ inbox: await api.listInbox() });
    } catch {
      /* ignore */
    }
  },

  async loadClients(opts) {
    const { filter, sort, query, archiveExpanded } = get();
    const effectiveFilter: ClientFilter =
      filter === "all_new" && archiveExpanded ? "all" : filter;
    try {
      const res = await api.listClients({
        filter: effectiveFilter,
        sort,
        q: query || undefined,
        limit: 120,
        offset: opts?.reset ? 0 : get().clients.length,
      });
      set({
        clients: opts?.reset === false ? [...get().clients, ...res.clients] : res.clients,
        clientsTotal: res.total,
      });
    } catch (e) {
      get().pushToast({
        kind: "error",
        title: "Не удалось загрузить CRM",
        detail: e instanceof Error ? e.message : String(e),
      });
    }
  },

  async selectClient(id) {
    if (!id) {
      set({ selectedClientId: null, clientDetail: null, activeApplicationId: null });
      return;
    }
    set({ selectedClientId: id, loadingDetail: true });
    try {
      const detail = await api.getClient(id);
      set({
        clientDetail: detail,
        loadingDetail: false,
        activeApplicationId:
          detail.applications.find((a) => a.is_new && a.is_unseen)?.id ??
          detail.applications[0]?.id ??
          null,
      });
      // Opening a client clears its "new" dots (§5.3).
      await api.markClientSeen(id).catch(() => undefined);
      const clients = get().clients.map((c) =>
        c.id === id ? { ...c, unseen_count: 0 } : c,
      );
      set({ clients });
    } catch (e) {
      set({ loadingDetail: false });
      get().pushToast({
        kind: "error",
        title: "Не удалось открыть клиента",
        detail: e instanceof Error ? e.message : String(e),
      });
    }
  },

  async reloadClient() {
    const id = get().selectedClientId;
    if (!id) return;
    try {
      const detail = await api.getClient(id);
      set({ clientDetail: detail });
    } catch {
      /* ignore */
    }
  },

  setFilter(f) {
    set({ filter: f, archiveExpanded: f === "all" || f === "archive" });
    void get().loadClients({ reset: true });
  },

  setSort(s) {
    set({ sort: s });
    void get().loadClients({ reset: true });
  },

  setQuery(q) {
    set({ query: q });
  },

  toggleArchive() {
    const next = !get().archiveExpanded;
    set({ archiveExpanded: next });
    void get().loadClients({ reset: true });
  },

  openSettings(section) {
    set({ settingsOpen: true, settingsSection: section ?? get().settingsSection });
  },
  closeSettings() {
    set({ settingsOpen: false });
  },
  openAuthors() {
    set({ authorsOpen: true });
  },
  closeAuthors() {
    set({ authorsOpen: false });
  },
  openComposer(applicationId) {
    set({ composerOpenFor: applicationId });
  },

  pushToast(t) {
    toastSeq += 1;
    const id = `toast-${toastSeq}`;
    set({ toasts: [...get().toasts, { ...t, id }] });
    const ttl = t.kind === "error" ? 9000 : 5200;
    window.setTimeout(() => get().dismissToast(id), ttl);
  },

  dismissToast(id) {
    set({ toasts: get().toasts.filter((t) => t.id !== id) });
  },

  setAiState(enabled, masked) {
    set({
      aiEnabled: enabled,
      aiKeyMasked: masked === undefined ? get().aiKeyMasked : masked,
    });
  },

  applySettings(s) {
    set({ settings: s });
  },

  async scanAll() {
    set({ scanning: true });
    try {
      const res = await api.scanAll();
      set({ lastScanAt: new Date().toISOString() });
      await Promise.all([
        get().refreshChannels(),
        get().refreshSyncStates(),
        get().loadClients({ reset: true }),
      ]);
      get().pushToast({
        kind: "info",
        title: "Синхронизация завершена",
        detail: `${res.new_count} новых · ${res.archive_count} в архиве${
          res.errors.length ? ` · ошибок: ${res.errors.length}` : ""
        }`,
      });
    } catch (e) {
      get().pushToast({
        kind: "error",
        title: "Синхронизация не удалась",
        detail: e instanceof Error ? e.message : String(e),
      });
    } finally {
      set({ scanning: false });
    }
  },

  async syncChannel(id) {
    try {
      await api.syncChannel(id);
      await Promise.all([
        get().refreshChannels(),
        get().refreshSyncStates(),
        get().loadClients({ reset: true }),
      ]);
      set({ lastScanAt: new Date().toISOString() });
    } catch (e) {
      get().pushToast({
        kind: "error",
        title: "Канал не синхронизирован",
        detail: e instanceof Error ? e.message : String(e),
      });
    }
  },

  updateApplication(app) {
    const detail = get().clientDetail;
    if (!detail) return;
    set({
      clientDetail: {
        ...detail,
        applications: detail.applications.map((a) => (a.id === app.id ? app : a)),
      },
    });
  },

  startRealtime() {
    if (stopRealtime) return stopRealtime;

    const handle = (event: UiEvent) => {
      const store = get();
      switch (event.type) {
        case "hello":
          set({ connected: true, aiEnabled: event.ai_enabled });
          break;
        case "new_application":
          store.pushToast({
            kind: "new",
            title: `Новая заявка: ${event.client_name}`,
            detail: `${event.preview} · ${event.channel}`,
            actionLabel: "Открыть",
            onAction: () => {
              void get().selectClient(event.client_id);
            },
          });
          void get().loadClients({ reset: true });
          void get().refreshChannels();
          void get().refreshStats();
          break;
        case "historical_ingested":
          void get().refreshChannels();
          void get().refreshSyncStates();
          break;
        case "merged":
          store.pushToast({
            kind: "merged",
            title: `Склеены заявки: ${event.client_name}`,
            detail: `${event.channels.join(" + ")} · ${event.count}`,
            actionLabel: "Показать",
            onAction: () => {
              void get().selectClient(event.client_id);
            },
          });
          void get().loadClients({ reset: true });
          break;
        case "outbound_sent":
          store.pushToast({
            kind: "sent",
            title: `Отправлено в ${event.channel}`,
            detail: event.recipient,
          });
          if (get().selectedClientId) void get().reloadClient();
          break;
        case "outbound_failed":
          store.pushToast({
            kind: "error",
            title: "Не удалось отправить",
            detail: event.error,
          });
          if (get().selectedClientId) void get().reloadClient();
          break;
        case "sync_finished":
          set({ lastScanAt: new Date().toISOString() });
          void get().refreshChannels();
          if (event.new_count > 0) void get().loadClients({ reset: true });
          break;
        case "channel_status":
          set({
            channels: get().channels.map((c) =>
              c.id === event.channel_id
                ? { ...c, online: event.online, last_error: event.error }
                : c,
            ),
          });
          break;
        case "mode_changed":
          set({ aiEnabled: event.ai_enabled });
          break;
        default:
          break;
      }
    };

    stopRealtime = subscribeEvents(handle, (connected) => set({ connected }));
    return stopRealtime;
  },
}));
