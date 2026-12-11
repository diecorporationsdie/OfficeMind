// SPDX-License-Identifier: AGPL-3.0-or-later
// OfficeMind — dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.

import { create } from "zustand";
import { api, type RunResult } from "@/lib/api";
import type {
  Desk,
  Director,
  DirectorEvent,
  Office,
  OfficeSummary,
  OfficesOverview,
} from "@/lib/types";

interface OfficeStore {
  offices: OfficeSummary[];
  overview: OfficesOverview | null;
  activeOfficeId: string | null;
  activeOffice: Office | null;
  events: DirectorEvent[];
  loading: boolean;
  loadingOffice: boolean;
  error: string | null;

  loadOffices: () => Promise<void>;
  openOffice: (id: string | null) => Promise<void>;
  refreshActive: () => Promise<void>;
  loadEvents: () => Promise<void>;
  createOffice: (body: { name: string; description?: string; color?: string }) => Promise<Office | null>;
  patchOffice: (id: string, body: Record<string, unknown>) => Promise<void>;
  deleteOffice: (id: string) => Promise<void>;
  runOffice: (id: string) => Promise<RunResult | null>;
  patchDirector: (officeId: string, body: Record<string, unknown>) => Promise<void>;
  createDesk: (
    officeId: string,
    body: {
      name: string;
      channel_id?: string;
      task?: string;
      input_kinds?: string[];
      output_schema?: Record<string, unknown>;
    },
  ) => Promise<Desk | null>;
  patchDesk: (id: string, body: Record<string, unknown>) => Promise<void>;
  deleteDesk: (id: string) => Promise<void>;
  runDesk: (id: string) => Promise<RunResult | null>;
}

export const useOfficeStore = create<OfficeStore>((set, get) => ({
  offices: [],
  overview: null,
  activeOfficeId: null,
  activeOffice: null,
  events: [],
  loading: false,
  loadingOffice: false,
  error: null,

  async loadOffices() {
    set({ loading: true });
    try {
      const [offices, overview] = await Promise.all([
        api.listOffices(),
        api.officesOverview().catch(() => null),
      ]);
      set({ offices, overview, loading: false, error: null });
      // Auto-select the first office so the app never opens on an empty screen.
      const current = get().activeOfficeId;
      if (!current && offices.length > 0) {
        await get().openOffice(offices[0].id);
      } else if (current && !offices.some((o) => o.id === current)) {
        await get().openOffice(offices[0]?.id ?? null);
      }
    } catch (e) {
      set({
        loading: false,
        error: e instanceof Error ? e.message : String(e),
      });
    }
  },

  async openOffice(id) {
    if (!id) {
      set({ activeOfficeId: null, activeOffice: null, events: [] });
      return;
    }
    set({ activeOfficeId: id, loadingOffice: true });
    try {
      const [office, events] = await Promise.all([
        api.getOffice(id),
        api.officeEvents(id, 60).catch(() => []),
      ]);
      set({ activeOffice: office, events, loadingOffice: false });
    } catch (e) {
      set({
        loadingOffice: false,
        error: e instanceof Error ? e.message : String(e),
      });
    }
  },

  async refreshActive() {
    const id = get().activeOfficeId;
    if (!id) return;
    try {
      const [office, events] = await Promise.all([
        api.getOffice(id),
        api.officeEvents(id, 60).catch(() => []),
      ]);
      set({ activeOffice: office, events });
      // Keep the hub cards in sync too.
      const offices = await api.listOffices().catch(() => null);
      if (offices) set({ offices });
    } catch {
      /* keep the previous state */
    }
  },

  async loadEvents() {
    const id = get().activeOfficeId;
    if (!id) return;
    try {
      set({ events: await api.officeEvents(id, 60) });
    } catch {
      /* ignore */
    }
  },

  async createOffice(body) {
    try {
      const office = await api.createOffice(body);
      await get().loadOffices();
      await get().openOffice(office.id);
      return office;
    } catch (e) {
      set({ error: e instanceof Error ? e.message : String(e) });
      return null;
    }
  },

  async patchOffice(id, body) {
    try {
      await api.patchOffice(id, body as never);
      await get().refreshActive();
      await get().loadOffices();
    } catch (e) {
      set({ error: e instanceof Error ? e.message : String(e) });
    }
  },

  async deleteOffice(id) {
    try {
      await api.deleteOffice(id);
      if (get().activeOfficeId === id) {
        set({ activeOfficeId: null, activeOffice: null, events: [] });
      }
      await get().loadOffices();
    } catch (e) {
      set({ error: e instanceof Error ? e.message : String(e) });
    }
  },

  async runOffice(id) {
    try {
      const res = await api.runOffice(id);
      await get().refreshActive();
      return res;
    } catch (e) {
      set({ error: e instanceof Error ? e.message : String(e) });
      return null;
    }
  },

  async patchDirector(officeId, body) {
    try {
      const director: Director = await api.patchDirector(officeId, body as never);
      const active = get().activeOffice;
      if (active && active.id === officeId) {
        set({ activeOffice: { ...active, director } });
      }
    } catch (e) {
      set({ error: e instanceof Error ? e.message : String(e) });
    }
  },

  async createDesk(officeId, body) {
    try {
      const desk = await api.createDesk(officeId, body as never);
      await get().refreshActive();
      return desk;
    } catch (e) {
      set({ error: e instanceof Error ? e.message : String(e) });
      return null;
    }
  },

  async patchDesk(id, body) {
    try {
      await api.patchDesk(id, body as never);
      await get().refreshActive();
    } catch (e) {
      set({ error: e instanceof Error ? e.message : String(e) });
    }
  },

  async deleteDesk(id) {
    try {
      await api.deleteDesk(id);
      await get().refreshActive();
    } catch (e) {
      set({ error: e instanceof Error ? e.message : String(e) });
    }
  },

  async runDesk(id) {
    try {
      const res = await api.runDesk(id);
      await get().refreshActive();
      return res;
    } catch (e) {
      set({ error: e instanceof Error ? e.message : String(e) });
      return null;
    }
  },
}));
