// SPDX-License-Identifier: AGPL-3.0-or-later
// OfficeMind — dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.

import * as React from "react";
import { AnimatePresence, motion } from "framer-motion";
import { ArrowUpDown, ChevronDown, Search, SlidersHorizontal } from "lucide-react";
import { useAppStore } from "@/stores/app";
import type { Client, ClientFilter, ClientSort } from "@/lib/types";
import { CHANNEL_META, STATUS_LABELS } from "@/lib/types";
import { avatarTint, cn, initials, plural, relativeTime } from "@/lib/utils";
import { EmptyState, Skeleton } from "@/components/ui/primitives";

const FILTERS: { id: ClientFilter; label: string; hint: string }[] = [
  { id: "all_new", label: "Все новые", hint: "Только клиенты с новыми сообщениями" },
  { id: "new", label: "Новые", hint: "Новые заявки" },
  { id: "in_progress", label: "В работе", hint: "Взяты в работу" },
  { id: "merged", label: "Склеенные ⚡", hint: "Склеенные из нескольких каналов" },
  { id: "hot", label: "Горячие 🔥", hint: "Высокий приоритет" },
  { id: "archive", label: "Архив", hint: "Только архивные, до точки старта" },
];

/** §4.2.1 — client list with search, filter chips and sort. */
export function ClientList() {
  const clients = useAppStore((s) => s.clients);
  const total = useAppStore((s) => s.clientsTotal);
  const filter = useAppStore((s) => s.filter);
  const sort = useAppStore((s) => s.sort);
  const query = useAppStore((s) => s.query);
  const selectedId = useAppStore((s) => s.selectedClientId);
  const loading = useAppStore((s) => s.booted && s.clients.length === 0);
  const archiveExpanded = useAppStore((s) => s.archiveExpanded);

  const setFilter = useAppStore((s) => s.setFilter);
  const setSort = useAppStore((s) => s.setSort);
  const setQuery = useAppStore((s) => s.setQuery);
  const loadClients = useAppStore((s) => s.loadClients);
  const selectClient = useAppStore((s) => s.selectClient);
  const toggleArchive = useAppStore((s) => s.toggleArchive);

  const [sortOpen, setSortOpen] = React.useState(false);
  const searchRef = React.useRef<HTMLInputElement>(null);

  // Ctrl/⌘+K focuses search (§9.5)
  React.useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        searchRef.current?.focus();
        searchRef.current?.select();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  // Debounced search
  React.useEffect(() => {
    const timer = window.setTimeout(() => {
      void loadClients({ reset: true });
    }, 220);
    return () => window.clearTimeout(timer);
  }, [query, loadClients]);

  const sortLabels: Record<ClientSort, string> = {
    activity: "По активности",
    count: "По числу заявок",
    alpha: "По алфавиту",
  };

  return (
    <section className="flex h-full w-[400px] shrink-0 flex-col border-r border-white/[0.06]">
      {/* search */}
      <div className="px-3 pb-2 pt-3">
        <div className="relative">
          <Search
            size={14}
            className="pointer-events-none absolute left-2.5 top-1/2 -translate-y-1/2 text-slate-500"
          />
          <input
            ref={searchRef}
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Поиск по имени, телефону, email, тексту заявки…"
            className="field pl-8 pr-14"
            aria-label="Поиск по клиентам"
          />
          <kbd className="mono pointer-events-none absolute right-2 top-1/2 -translate-y-1/2 rounded border border-white/10 bg-white/[0.04] px-1 py-[1px] text-[10px] text-slate-500">
            ⌘K
          </kbd>
        </div>
      </div>

      {/* filter chips */}
      <div className="flex flex-wrap gap-1 px-3 pb-2">
        {FILTERS.map((f) => (
          <button
            key={f.id}
            type="button"
            title={f.hint}
            onClick={() => setFilter(f.id)}
            className={cn(
              "rounded-full px-2.5 py-1 text-[11px] font-medium transition-all duration-150",
              filter === f.id
                ? "bg-amber-500/20 text-amber-200 ring-1 ring-inset ring-amber-500/40"
                : "bg-white/[0.04] text-slate-400 ring-1 ring-inset ring-white/[0.06] hover:bg-white/[0.07] hover:text-slate-200",
            )}
          >
            {f.label}
          </button>
        ))}
      </div>

      {/* sort + count */}
      <div className="flex items-center justify-between border-b border-white/[0.05] px-3 pb-2">
        <div className="relative">
          <button
            type="button"
            onClick={() => setSortOpen((v) => !v)}
            className="btn-ghost gap-1 px-1.5 py-1 text-[11px] text-slate-400"
          >
            <ArrowUpDown size={12} />
            {sortLabels[sort]}
            <ChevronDown size={11} />
          </button>
          <AnimatePresence>
            {sortOpen ? (
              <motion.div
                initial={{ opacity: 0, y: -4 }}
                animate={{ opacity: 1, y: 0 }}
                exit={{ opacity: 0, y: -4 }}
                className="glass absolute left-0 top-7 z-30 w-44 rounded-control p-1"
              >
                {(Object.keys(sortLabels) as ClientSort[]).map((key) => (
                  <button
                    key={key}
                    type="button"
                    onClick={() => {
                      setSort(key);
                      setSortOpen(false);
                    }}
                    className={cn(
                      "block w-full rounded px-2 py-1.5 text-left text-xs",
                      sort === key
                        ? "bg-amber-500/15 text-amber-200"
                        : "text-slate-300 hover:bg-white/[0.06]",
                    )}
                  >
                    {sortLabels[key]}
                  </button>
                ))}
              </motion.div>
            ) : null}
          </AnimatePresence>
        </div>

        <span className="mono text-[11px] text-slate-500">
          {total} {plural(total, "клиент", "клиента", "клиентов")}
        </span>
      </div>

      {/* list */}
      <div className="flex-1 overflow-y-auto px-2 py-1.5">
        {loading ? (
          <div className="space-y-1.5 px-1">
            {Array.from({ length: 7 }).map((_, i) => (
              <div key={i} className="flex items-center gap-2.5 rounded-control px-2 py-2">
                <Skeleton className="h-8 w-8 rounded-full" />
                <div className="flex-1 space-y-1.5">
                  <Skeleton className="h-3 w-2/3" />
                  <Skeleton className="h-2.5 w-1/3" />
                </div>
              </div>
            ))}
          </div>
        ) : clients.length === 0 ? (
          <EmptyState
            icon={query ? "search" : "inbox"}
            title={query ? "Ничего не найдено" : "Пока нет клиентов"}
            description={
              query
                ? "Попробуйте другой запрос — поиск идёт по имени, контактам и тексту заявок."
                : "Подключите канал и запустите сканирование: заявки появятся здесь автоматически."
            }
          />
        ) : (
          <div className="space-y-0.5">
            <AnimatePresence initial={false}>
              {clients.map((client) => (
                <ClientRow
                  key={client.id}
                  client={client}
                  active={client.id === selectedId}
                  onClick={() => void selectClient(client.id)}
                />
              ))}
            </AnimatePresence>

            {/* §5.5 — lazy archive pagination */}
            {filter === "all_new" || filter === "all" ? (
              <div className="px-2 pb-2 pt-1">
                <button
                  type="button"
                  onClick={toggleArchive}
                  className="w-full rounded-control border border-white/[0.06] bg-white/[0.02] py-1.5 text-[11px] text-slate-400 transition-colors hover:bg-white/[0.05] hover:text-slate-200"
                >
                  {archiveExpanded ? "Скрыть архив" : "Показать архив"}
                </button>
              </div>
            ) : null}
          </div>
        )}
      </div>
    </section>
  );
}

function ClientRow({
  client,
  active,
  onClick,
}: {
  client: Client;
  active: boolean;
  onClick: () => void;
}) {
  const merged = client.is_merged;
  const archiveOnly = client.is_archive_only;

  return (
    <motion.button
      type="button"
      layout
      initial={{ opacity: 0, y: 4 }}
      animate={{ opacity: 1, y: 0 }}
      exit={{ opacity: 0 }}
      transition={{ type: "spring", stiffness: 480, damping: 38 }}
      onClick={onClick}
      className={cn(
        "relative flex w-full items-center gap-2.5 rounded-control px-2 py-2 text-left transition-colors",
        active ? "bg-white/[0.06]" : "hover:bg-white/[0.035]",
        active && (merged ? "rail-merged" : "rail-active"),
        archiveOnly && !active && "opacity-65",
        client.unseen_count > 0 && "animate-row-flash",
      )}
    >
      <span
        className={cn(
          "grid h-8 w-8 shrink-0 place-items-center rounded-full bg-gradient-to-br text-[11px] font-semibold",
          avatarTint(client.id),
          archiveOnly && "grayscale",
        )}
        aria-hidden="true"
      >
        {initials(client.name)}
      </span>

      <span className="min-w-0 flex-1">
        <span className="flex items-center gap-1.5">
          <span
            className={cn(
              "truncate text-[13px] font-medium",
              archiveOnly ? "text-slate-400" : "text-slate-100",
            )}
          >
            {client.name}
          </span>
          {merged ? (
            <span
              className="pill-merged shrink-0 px-1 py-[1px] text-[10px]"
              title={`Склеено из ${client.merged_channels.length || client.app_count} каналов`}
            >
              ⚡ {client.merged_channels.length || client.app_count}
            </span>
          ) : null}
          {client.unseen_count > 0 ? (
            <span className="h-1.5 w-1.5 shrink-0 rounded-full bg-amber-400 shadow-amber-glow" />
          ) : null}
        </span>

        <span className="mt-0.5 flex items-center gap-1.5">
          {client.channel_types.slice(0, 4).map((type) => (
            <span key={type} title={CHANNEL_META[type]?.label ?? type} className="text-[10px]">
              {CHANNEL_META[type]?.icon ?? "•"}
            </span>
          ))}
          <span className="mono truncate text-[10.5px] text-slate-500">
            {client.phone_masked ?? client.email_masked ?? "без контактов"}
          </span>
        </span>
      </span>

      <span className="flex shrink-0 flex-col items-end gap-1">
        <span
          className={cn(
            "pill-status px-1.5 py-[1px] text-[10px]",
            client.status === "new" && "bg-neon-500/15 text-neon-400 ring-neon-500/30",
            client.status === "in_progress" && "bg-amber-500/15 text-amber-300 ring-amber-500/30",
            client.status === "answered" && "bg-success-500/15 text-success-400 ring-success-500/30",
            client.status === "archive" && "bg-white/[0.05] text-archive-100",
          )}
        >
          {STATUS_LABELS[client.status]}
        </span>
        <span className="mono text-[10px] text-slate-500">{relativeTime(client.last_activity)}</span>
      </span>

      {archiveOnly ? (
        <span className="absolute right-1.5 top-1.5 rounded bg-white/[0.06] px-1 text-[9px] text-archive-100">
          архив
        </span>
      ) : null}
    </motion.button>
  );
}

/** Small toolbar shown above the client card. */
export function CrmToolbar({ onToggleSidebar }: { onToggleSidebar?: () => void }) {
  const aiEnabled = useAppStore((s) => s.aiEnabled);
  const openSettings = useAppStore((s) => s.openSettings);
  const stats = useAppStore((s) => s.stats);

  if (aiEnabled) return null;

  return (
    <div className="flex items-center gap-2 border-b border-amber-500/20 bg-amber-500/[0.06] px-4 py-1.5">
      <span className="text-xs text-amber-200/90">
        🟡 Ручной режим. Классификация эвристическая, склейка по жёстким ключам.
      </span>
      <button
        type="button"
        onClick={() => openSettings("ai")}
        className="ml-auto text-xs font-medium text-amber-400 hover:text-amber-300"
      >
        Подключить DeepSeek →
      </button>
      {onToggleSidebar ? (
        <button
          type="button"
          onClick={onToggleSidebar}
          className="btn-ghost h-6 w-6 p-0"
          aria-label="Свойства"
        >
          <SlidersHorizontal size={13} />
        </button>
      ) : null}
      {stats.unseen_count > 0 ? (
        <span className="mono text-[10.5px] text-amber-300/80">{stats.unseen_count} новых</span>
      ) : null}
    </div>
  );
}
