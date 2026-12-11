// SPDX-License-Identifier: AGPL-3.0-or-later
// OfficeMind — dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.

import { motion } from "framer-motion";
import { Activity, Settings2, Sparkles, Users } from "lucide-react";
import { useAppStore } from "@/stores/app";
import { useOfficeStore } from "@/stores/offices";
import { cn, formatTime } from "@/lib/utils";
import { OfficeSwitcher } from "@/components/OfficeHub";

/** §3 — thin glass menu bar, 48–56px, futuristic. */
export function MenuBar() {
  const version = useAppStore((s) => s.version);
  const aiEnabled = useAppStore((s) => s.aiEnabled);
  const connected = useAppStore((s) => s.connected);
  const openSettings = useAppStore((s) => s.openSettings);
  const openAuthors = useAppStore((s) => s.openAuthors);
  const lastScanAt = useAppStore((s) => s.lastScanAt);
  const scanning = useAppStore((s) => s.scanning);
  const scanAll = useAppStore((s) => s.scanAll);
  const refreshActive = useOfficeStore((s) => s.refreshActive);
  const activeOfficeId = useOfficeStore((s) => s.activeOfficeId);

  const onScan = async () => {
    await scanAll();
    if (activeOfficeId) await refreshActive();
  };

  return (
    <header className="relative flex h-[52px] shrink-0 items-center justify-between border-b border-white/[0.07] bg-void-900/75 px-4 backdrop-blur-holo">
      {/* plasma hairline under the bar */}
      <span className="pointer-events-none absolute inset-x-0 bottom-0 h-px bg-gradient-to-r from-transparent via-plasma-500/35 to-transparent" />

      {/* Left: logo + product + version + office switcher */}
      <div className="flex items-center gap-2.5">
        <div className="relative grid h-7 w-7 place-items-center rounded-[9px] bg-gradient-to-br from-plasma-400 to-plasma-600 shadow-plasma-glow">
          <svg width="16" height="16" viewBox="0 0 16 16" fill="none" aria-hidden="true">
            <rect x="1.5" y="3.5" width="13" height="9" rx="2" stroke="#05070B" strokeWidth="1.4" />
            <path
              d="M2 4.5l5.2 4a1.4 1.4 0 0 0 1.6 0L14 4.5"
              stroke="#05070B"
              strokeWidth="1.4"
              strokeLinecap="round"
            />
          </svg>
        </div>
        <span className="text-[15px] font-semibold tracking-tight text-white">OfficeMind</span>
        <span className="mono rounded bg-white/[0.05] px-1.5 py-0.5 text-[11px] text-slate-400">
          v{version}
        </span>
        <span
          className={cn(
            "flex items-center gap-1 text-[10px]",
            connected ? "text-plasma-400" : "text-slate-500",
          )}
          title={connected ? "Локальный API подключён" : "Нет связи с локальным API"}
        >
          <span
            className={cn(
              "h-1 w-1 rounded-full",
              connected ? "bg-plasma-400 shadow-plasma-glow" : "bg-slate-600",
            )}
          />
          {connected ? "LINK" : "OFF"}
        </span>

        <span className="mx-0.5 h-4 w-px bg-white/[0.08]" />
        <OfficeSwitcher onOpenHub={() => undefined} />
      </div>

      {/* Right: scan, mode badge, authors, settings */}
      <div className="flex items-center gap-1.5">
        <button
          type="button"
          onClick={() => void onScan()}
          disabled={scanning}
          className="btn-ghost gap-1.5 text-xs"
          title="Синхронизировать все каналы"
        >
          <Activity size={14} className={scanning ? "animate-pulse text-plasma-400" : ""} />
          <span className="hidden text-slate-400 sm:inline">
            {scanning ? "Сканирую…" : lastScanAt ? `скан ${formatTime(lastScanAt)}` : "Сканировать"}
          </span>
        </button>

        <div className="mx-1 h-5 w-px bg-white/[0.08]" />

        {/* §3.1 — mode badge */}
        <motion.button
          type="button"
          onClick={() => openSettings("ai")}
          whileHover={{ scale: 1.02 }}
          whileTap={{ scale: 0.98 }}
          className={cn(
            "flex items-center gap-1.5 rounded-full border px-2.5 py-1 text-[11px] font-medium transition-colors",
            aiEnabled
              ? "border-plasma-500/40 bg-plasma-500/10 text-plasma-300"
              : "border-amber-500/35 bg-amber-500/10 text-amber-300",
            !aiEnabled && "animate-amber-pulse",
          )}
          title={
            aiEnabled
              ? "DeepSeek подключён: авто-классификация и семантическая склейка"
              : "Ручной режим: эвристика, склейка по жёстким ключам, ручной ответ доступен полностью"
          }
        >
          {aiEnabled ? <Sparkles size={12} /> : <span aria-hidden="true">🟡</span>}
          {aiEnabled ? "AI: DeepSeek" : "Manual"}
        </motion.button>

        <button
          type="button"
          onClick={openAuthors}
          className="btn-ghost gap-1.5 text-xs text-slate-300"
          title="Авторы"
        >
          <Users size={14} />
          <span className="hidden md:inline">Авторы</span>
        </button>

        <button
          type="button"
          onClick={() => openSettings()}
          className="btn-ghost gap-1.5 text-xs text-slate-300"
          title="Настройки (Ctrl+,)"
          aria-label="Настройки"
        >
          <Settings2 size={15} />
        </button>
      </div>
    </header>
  );
}
