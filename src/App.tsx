// SPDX-License-Identifier: AGPL-3.0-or-later
// OfficeMind — dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.

import * as React from "react";
import { MenuBar } from "@/components/MenuBar";
import { ChannelsPanel } from "@/components/ChannelsPanel";
import { ClientList } from "@/components/ClientList";
import { ClientCard } from "@/components/ClientCard";
import { SettingsDrawer } from "@/components/SettingsDrawer";
import { AuthorsPopover } from "@/components/AuthorsPopover";
import { Toasts } from "@/components/Toasts";
import { InboxPanel } from "@/components/InboxPanel";
import { OfficeHub } from "@/components/OfficeHub";
import { OfficeView } from "@/components/OfficeView";
import { useAppStore } from "@/stores/app";
import { useOfficeStore } from "@/stores/offices";
import { isDemoMode } from "@/lib/api";
import { cn } from "@/lib/utils";
import { Cpu, Inbox, LayoutGrid, Radio } from "lucide-react";

type View = "hub" | "office" | "crm";

/** §4 — the whole application shell, now organized around offices. */
export function App() {
  const bootstrap = useAppStore((s) => s.bootstrap);
  const startRealtime = useAppStore((s) => s.startRealtime);
  const booted = useAppStore((s) => s.booted);
  const bootError = useAppStore((s) => s.bootError);
  const openSettings = useAppStore((s) => s.openSettings);
  const aiEnabled = useAppStore((s) => s.aiEnabled);
  const refreshInbox = useAppStore((s) => s.refreshInbox);
  const loadOffices = useOfficeStore((s) => s.loadOffices);
  const activeOfficeId = useOfficeStore((s) => s.activeOfficeId);
  const refreshActive = useOfficeStore((s) => s.refreshActive);

  const [view, setView] = React.useState<View>("hub");
  const [inboxOpen, setInboxOpen] = React.useState(false);
  const [demo, setDemo] = React.useState(false);

  React.useEffect(() => {
    void bootstrap().then(() => setDemo(isDemoMode()));
    void loadOffices();
    const stop = startRealtime();
    return () => {
      stop();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // §9.5 — global hotkeys
  React.useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const mod = e.ctrlKey || e.metaKey;
      if (mod && e.key === ",") {
        e.preventDefault();
        openSettings();
      }
      if (mod && e.key.toLowerCase() === "1") {
        e.preventDefault();
        setView("hub");
      }
      if (mod && e.key.toLowerCase() === "2") {
        e.preventDefault();
        setView("office");
      }
      if (mod && e.key.toLowerCase() === "3") {
        e.preventDefault();
        setView("crm");
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [openSettings]);

  // Refresh the active office when realtime events land.
  React.useEffect(() => {
    if (view !== "office" || !activeOfficeId) return;
    const timer = window.setInterval(() => void refreshActive(), 15000);
    return () => window.clearInterval(timer);
  }, [view, activeOfficeId, refreshActive]);

  const nav: { id: View; label: string; icon: React.ReactNode; hint: string }[] = [
    { id: "hub", label: "Офисы", icon: <LayoutGrid size={12} />, hint: "Ctrl+1" },
    { id: "office", label: "Офис", icon: <Cpu size={12} />, hint: "Ctrl+2" },
    { id: "crm", label: "CRM", icon: <Radio size={12} />, hint: "Ctrl+3" },
  ];

  return (
    <div className="flex h-full flex-col overflow-hidden">
      <MenuBar />

      {demo ? <DemoBanner /> : null}

      {bootError ? (
        <div className="flex flex-1 items-center justify-center p-8">
          <div className="deck max-w-lg p-5">
            <p className="text-sm font-semibold text-danger-400">
              Не удалось запустить локальный API
            </p>
            <p className="mt-2 text-[12px] leading-relaxed text-slate-400">{bootError}</p>
            <button type="button" className="btn-accent mt-3" onClick={() => void bootstrap()}>
              Повторить
            </button>
          </div>
        </div>
      ) : (
        <>
          {/* View switcher — a futuristic segmented control */}
          <div className="flex shrink-0 items-center gap-1 border-b border-white/[0.05] bg-void-900/50 px-3 py-1.5">
            {nav.map((item) => (
              <button
                key={item.id}
                type="button"
                onClick={() => setView(item.id)}
                disabled={item.id === "office" && !activeOfficeId}
                title={item.hint}
                className={cn(
                  "flex items-center gap-1.5 rounded-control px-2.5 py-1 text-[11.5px] font-medium transition-all",
                  view === item.id
                    ? "bg-plasma-500/12 text-plasma-200 ring-1 ring-inset ring-plasma-500/30"
                    : "text-slate-500 hover:bg-white/[0.05] hover:text-slate-300",
                  item.id === "office" && !activeOfficeId && "opacity-40",
                )}
              >
                {item.icon}
                {item.label}
              </button>
            ))}
            <span className="ml-auto flex items-center gap-1.5">
              <span className="telemetry">{aiEnabled ? "NEURAL" : "MANUAL"}</span>
              <span
                className={cn(
                  "h-1 w-1 rounded-full",
                  aiEnabled ? "bg-plasma-400" : "bg-amber-400",
                )}
              />
            </span>
          </div>

          <div className="min-h-0 flex-1">
            {view === "hub" ? (
              <OfficeHub onOpened={() => setView("office")} />
            ) : view === "office" ? (
              <OfficeView onOpenHub={() => setView("hub")} />
            ) : (
              <div className="flex h-full">
                <ChannelsPanel />
                <div className="flex min-w-0 flex-1 flex-col">
                  <div className="flex min-h-0 flex-1">
                    <ClientList />
                    <ClientCard />
                  </div>
                </div>
              </div>
            )}
          </div>
        </>
      )}

      {/* status bar */}
      <footer className="flex h-6 shrink-0 items-center gap-3 border-t border-white/[0.06] bg-void-950/70 px-3">
        <span className="telemetry">
          {aiEnabled ? "AI: DEEPSEEK" : "MANUAL MODE"} · LOCAL · NO CLOUD
        </span>
        <button
          type="button"
          onClick={() => {
            setInboxOpen(true);
            void refreshInbox();
          }}
          className="ml-auto flex items-center gap-1 text-[10px] text-slate-500 hover:text-plasma-400"
        >
          <Inbox size={10} /> Инбокс
        </button>
        {!booted ? (
          <span className="telemetry text-plasma-500/70">INITIALIZING…</span>
        ) : null}
      </footer>

      <SettingsDrawer />
      <AuthorsPopover />
      <Toasts />
      {inboxOpen ? <InboxPanel onClose={() => setInboxOpen(false)} /> : null}
    </div>
  );
}

/**
 * Honest label for the public web demo: the real product is a local desktop app
 * with a Rust backend, and this page is a static, in-memory preview of the UI.
 */
function DemoBanner() {
  return (
    <div className="flex shrink-0 items-center gap-2 border-b border-amber-500/25 bg-amber-500/[0.07] px-4 py-1.5">
      <span className="text-[11px] text-amber-300" aria-hidden="true">
        ◈
      </span>
      <p className="text-[11px] leading-snug text-amber-200/90">
        <span className="font-medium">Демо-режим.</span> Это статический предпросмотр интерфейса
        с данными в памяти — каналы не подключены, сообщения не отправляются. Рабочая версия —
        десктопное приложение OfficeMind с локальным Rust-бэкендом.
      </p>
      <a
        href="https://github.com/"
        onClick={(e) => e.preventDefault()}
        className="ml-auto hidden shrink-0 text-[10.5px] font-medium text-amber-400 hover:text-amber-300 md:inline"
        title="Публичная версия распространяется по AGPLv3/GPLv3"
      >
        AGPLv3 · коммерческая лицензия
      </a>
    </div>
  );
}
