// SPDX-License-Identifier: AGPL-3.0-or-later
// OfficeMind — dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.

import * as React from "react";
import { AnimatePresence, motion } from "framer-motion";
import {
  Activity,
  ArrowDownToLine,
  BrainCircuit,
  ChevronDown,
  Cpu,
  Gauge,
  Layers,
  Pause,
  Play,
  Plus,
  RefreshCw,
  Settings2,
  Trash2,
  X,
  Zap,
} from "lucide-react";
import { useOfficeStore } from "@/stores/offices";
import { useAppStore } from "@/stores/app";
import type { Desk, Director, InputKind, Office } from "@/lib/types";
import {
  CHANNEL_META,
  CHANNEL_ORDER,
  DESK_STATUS_LABELS,
  INPUT_KIND_META,
  officeColor,
} from "@/lib/types";
import { cn, formatDateTime, plural, relativeTime } from "@/lib/utils";
import { EmptyState, Skeleton, Spinner } from "@/components/ui/primitives";

/**
 * The office workspace: the Director core on top, the desks grid below.
 *
 * Data flows bottom-up: each desk fetches its channel, normalizes to the shared
 * contract, and pushes to the Director, who owns dedupe, merge and CRM writes.
 */
export function OfficeView({ onOpenHub }: { onOpenHub: () => void }) {
  const office = useOfficeStore((s) => s.activeOffice);
  const events = useOfficeStore((s) => s.events);
  const loading = useOfficeStore((s) => s.loadingOffice);
  const runOffice = useOfficeStore((s) => s.runOffice);
  const patchOffice = useOfficeStore((s) => s.patchOffice);
  const pushToast = useAppStore((s) => s.pushToast);

  const [createDeskOpen, setCreateDeskOpen] = React.useState(false);
  const [directorOpen, setDirectorOpen] = React.useState(false);
  const [running, setRunning] = React.useState(false);

  if (loading && !office) {
    return (
      <div className="space-y-3 p-6">
        <Skeleton className="h-28 w-full rounded-card" />
        <Skeleton className="h-40 w-full rounded-card" />
      </div>
    );
  }

  if (!office) {
    return (
      <EmptyState
        title="Офис не выбран"
        description="Выберите офис в списке или создайте новый."
        action={
          <button type="button" className="btn-accent" onClick={onOpenHub}>
            К списку офисов
          </button>
        }
      />
    );
  }

  const tint = officeColor(office.color);
  const paused = office.status === "paused";

  const run = async () => {
    setRunning(true);
    const res = await runOffice(office.id);
    setRunning(false);
    if (res) {
      pushToast({
        kind: res.errors.length > 0 ? "error" : "info",
        title: `Офис «${office.name}» обработан`,
        detail: `${res.new_count} новых · ${res.archive_count} в архиве${
          res.errors.length ? ` · ошибок: ${res.errors.length}` : ""
        }`,
      });
    }
  };

  return (
    <div className="flex h-full min-h-0 flex-col overflow-hidden">
      {/* Office header */}
      <div className="flex shrink-0 items-center gap-3 border-b border-white/[0.06] px-5 py-3">
        <button
          type="button"
          onClick={onOpenHub}
          className="btn-ghost h-7 gap-1 px-2 text-[11px] text-slate-400"
        >
          <Layers size={12} /> Офисы
        </button>
        <span className="h-4 w-px bg-white/[0.08]" />
        <span className={cn("h-2 w-2 rounded-full", paused ? "bg-slate-600" : tint.dot)} />
        <h1 className="text-[15px] font-semibold tracking-tight text-slate-100">{office.name}</h1>
        {office.description ? (
          <span className="hidden max-w-xs truncate text-[11.5px] text-slate-500 md:inline">
            {office.description}
          </span>
        ) : null}

        <div className="ml-auto flex items-center gap-1.5">
          <button
            type="button"
            onClick={() => void patchOffice(office.id, { status: paused ? "idle" : "paused" })}
            className="btn-ghost h-7 gap-1 px-2 text-[11px]"
            title={paused ? "Снять паузу" : "Поставить офис на паузу"}
          >
            {paused ? <Play size={11} /> : <Pause size={11} />}
            {paused ? "Продолжить" : "Пауза"}
          </button>
          <button
            type="button"
            onClick={() => void run()}
            disabled={running || paused}
            className="btn-secondary h-7 gap-1 px-2 text-[11px]"
          >
            {running ? <Spinner /> : <RefreshCw size={11} />}
            Запустить
          </button>
        </div>
      </div>

      <div className="min-h-0 flex-1 overflow-y-auto px-5 py-4">
        {/* Director core */}
        <DirectorCore
          office={office}
          onConfigure={() => setDirectorOpen(true)}
          onOpenHub={onOpenHub}
        />

        {/* Data-flow visual */}
        <FlowDiagram desks={office.desks.length} />

        {/* Desks */}
        <div className="mt-5">
          <div className="mb-2.5 flex items-center justify-between">
            <h2 className="flex items-center gap-1.5 text-[12px] font-semibold uppercase tracking-wider text-slate-400">
              <Cpu size={12} /> Столы
              <span className="mono ml-1 text-[10.5px] font-normal normal-case text-slate-600">
                {office.desks.length} {plural(office.desks.length, "стол", "стола", "столов")}
              </span>
            </h2>
            <button
              type="button"
              onClick={() => setCreateDeskOpen(true)}
              className="btn-secondary h-7 gap-1 px-2 text-[11px]"
            >
              <Plus size={11} /> Новый стол
            </button>
          </div>

          {office.desks.length === 0 ? (
            <div className="deck px-6 py-8 text-center">
              <p className="text-[13px] text-slate-300">В офисе пока нет столов</p>
              <p className="mx-auto mt-1.5 max-w-md text-[11.5px] leading-relaxed text-slate-500">
                Стол — это рабочее место: назначьте ему задачу, входные данные (мессенджер,
                почта) и аккаунт. Стол структурирует поток и отправляет его Директору.
              </p>
              <button
                type="button"
                className="btn-accent mt-4 gap-1.5"
                onClick={() => setCreateDeskOpen(true)}
              >
                <Plus size={12} /> Создать стол
              </button>
            </div>
          ) : (
            <div className="grid grid-cols-1 gap-2.5 md:grid-cols-2 xl:grid-cols-3">
              <AnimatePresence initial={false}>
                {office.desks.map((desk) => (
                  <DeskCard key={desk.id} desk={desk} officePaused={paused} />
                ))}
              </AnimatePresence>
            </div>
          )}
        </div>

        {/* Director feed */}
        <div className="mt-5">
          <h2 className="mb-2 flex items-center gap-1.5 text-[12px] font-semibold uppercase tracking-wider text-slate-400">
            <Activity size={12} /> Лента директора
          </h2>
          <DirectorFeed events={events} desks={office.desks} />
        </div>
      </div>

      <AnimatePresence>
        {createDeskOpen ? (
          <CreateDeskModal office={office} onClose={() => setCreateDeskOpen(false)} />
        ) : null}
        {directorOpen ? (
          <DirectorModal office={office} onClose={() => setDirectorOpen(false)} />
        ) : null}
      </AnimatePresence>
    </div>
  );
}

/** The Director: the orchestrator entity at the heart of the office. */
function DirectorCore({
  office,
  onConfigure,
  onOpenHub,
}: {
  office: Office;
  onConfigure: () => void;
  onOpenHub: () => void;
}) {
  const director = office.director;
  const tint = officeColor(office.color);
  const working = office.stats.active_desks > 0;

  return (
    <div
      className={cn(
        "deck scanline relative flex flex-col items-center px-5 py-5 text-center",
        tint.ring,
      )}
    >
      {/* Orbital rings around the core */}
      <div className="relative mb-3 grid h-24 w-24 place-items-center">
        <span className="absolute inset-0 animate-spin-slow rounded-full border border-dashed border-plasma-500/25" />
        <span className="absolute inset-2.5 animate-spin-reverse rounded-full border border-flux-400/20" />
        <span className="absolute inset-5 rounded-full border border-plasma-500/30" />
        <span
          className={cn(
            "absolute inset-7 rounded-full bg-plasma-500/15 blur-md",
            working && "animate-core-breathe",
          )}
        />
        <BrainCircuit
          size={26}
          className={cn("relative text-plasma-300", working && "animate-core-breathe")}
        />
      </div>

      <div className="flex items-center gap-2">
        <span className="telemetry">ORCHESTRATOR</span>
        <span
          className={cn(
            "pill px-1.5 py-[1px] text-[9.5px] uppercase tracking-wide",
            working
              ? "bg-plasma-500/15 text-plasma-300 ring-1 ring-inset ring-plasma-500/35"
              : "bg-white/[0.06] text-slate-400",
          )}
        >
          {working ? "обрабатывает" : "ожидает"}
        </span>
      </div>

      <h2 className="mt-1 text-[16px] font-semibold tracking-tight text-slate-100">
        {director?.name ?? "Директор"}
      </h2>
      <p className="mt-0.5 max-w-md text-[11.5px] leading-relaxed text-slate-500">
        Принимает структурированные данные со столов, устраняет дубли и склеивает заявки
        в единую CRM.
      </p>

      {/* Director telemetry */}
      <div className="mt-3.5 grid w-full max-w-lg grid-cols-2 gap-2 sm:grid-cols-4">
        <Stat label="Столов" value={office.stats.desks} />
        <Stat label="В работе" value={office.stats.active_desks} accent />
        <Stat label="Очередь" value={office.stats.queue_depth} />
        <Stat label="Склеено" value={office.stats.merged_clients} />
      </div>

      <div className="mt-3 flex flex-wrap items-center justify-center gap-1.5">
        <span className="pill-status px-2 py-[2px] text-[10px]">
          {director?.strategy_label ?? "Жёсткие ключи + семантика"}
        </span>
        {director?.dedupe_enabled ? (
          <span className="pill-live px-2 py-[2px] text-[10px]">дедуп вкл</span>
        ) : null}
        {director?.crm_autocreate ? (
          <span className="pill bg-white/[0.05] text-slate-400">CRM автосоздание</span>
        ) : null}
        {director?.last_report_at ? (
          <span className="mono text-[10px] text-slate-600">
            отчёт {relativeTime(director.last_report_at)}
          </span>
        ) : null}
      </div>

      <button
        type="button"
        onClick={onConfigure}
        className="btn-ghost mt-3 h-6 gap-1 px-2 text-[10.5px] text-slate-400"
      >
        <Settings2 size={10} /> Настроить директора
      </button>

      <button type="button" onClick={onOpenHub} className="sr-only">
        Все офисы
      </button>
    </div>
  );
}

function Stat({ label, value, accent }: { label: string; value: number; accent?: boolean }) {
  return (
    <div className="rounded-control border border-white/[0.06] bg-white/[0.02] px-2 py-1.5">
      <p
        className={cn(
          "font-mono text-[15px] leading-none tabular-nums",
          accent ? "text-plasma-300" : "text-slate-200",
        )}
      >
        {value}
      </p>
      <p className="telemetry mt-1">{label}</p>
    </div>
  );
}

/** A small animated diagram: desks → director → CRM. */
function FlowDiagram({ desks }: { desks: number }) {
  return (
    <div className="mt-3 flex items-center justify-center gap-3 rounded-control border border-white/[0.05] bg-white/[0.015] px-4 py-2.5">
      <span className="telemetry">{desks} столов</span>
      <svg width="120" height="16" viewBox="0 0 120 16" className="shrink-0" aria-hidden="true">
        <defs>
          <linearGradient id="flow" x1="0" y1="0" x2="1" y2="0">
            <stop offset="0%" stopColor="rgba(0,229,192,0)" />
            <stop offset="50%" stopColor="rgba(0,229,192,0.85)" />
            <stop offset="100%" stopColor="rgba(0,229,192,0)" />
          </linearGradient>
        </defs>
        <line
          x1="2"
          y1="8"
          x2="118"
          y2="8"
          stroke="url(#flow)"
          strokeWidth="1.5"
          strokeDasharray="6 6"
          className="animate-data-flow"
        />
        <circle cx="60" cy="8" r="2" fill="#00E5C0" />
      </svg>
      <span className="telemetry">директор</span>
      <ArrowDownToLine size={11} className="text-slate-600" />
      <span className="telemetry">единый API → CRM</span>
    </div>
  );
}

function DeskCard({ desk, officePaused }: { desk: Desk; officePaused: boolean }) {
  const patchDesk = useOfficeStore((s) => s.patchDesk);
  const deleteDesk = useOfficeStore((s) => s.deleteDesk);
  const runDesk = useOfficeStore((s) => s.runDesk);
  const pushToast = useAppStore((s) => s.pushToast);

  const [menuOpen, setMenuOpen] = React.useState(false);
  const [running, setRunning] = React.useState(false);
  const ref = React.useRef<HTMLDivElement>(null);

  React.useEffect(() => {
    if (!menuOpen) return;
    const onDoc = (e: MouseEvent) => {
      if (ref.current && !ref.current.contains(e.target as Node)) setMenuOpen(false);
    };
    document.addEventListener("mousedown", onDoc);
    return () => document.removeEventListener("mousedown", onDoc);
  }, [menuOpen]);

  const meta = desk.channel_type ? CHANNEL_META[desk.channel_type] : null;
  const paused = desk.status === "paused" || officePaused;
  const working = desk.status === "working";
  const errored = desk.status === "error";

  const run = async () => {
    setRunning(true);
    const res = await runDesk(desk.id);
    setRunning(false);
    if (res) {
      pushToast({
        kind: res.errors.length ? "error" : "info",
        title: `Стол «${desk.name}»`,
        detail: `${res.new_count} новых${res.errors.length ? ` · ${res.errors[0]}` : ""}`,
      });
    }
  };

  return (
    <motion.div
      layout
      initial={{ opacity: 0, y: 8 }}
      animate={{ opacity: 1, y: 0 }}
      exit={{ opacity: 0, scale: 0.97 }}
      transition={{ type: "spring", stiffness: 420, damping: 34 }}
      className={cn(
        "deck relative flex flex-col p-3",
        paused && "opacity-60",
        working && "border-plasma-500/35",
        errored && "border-danger-500/35",
      )}
    >
      {working ? <span className="scanline absolute inset-0 rounded-card" /> : null}

      <div className="flex items-start gap-2">
        <span
          className="grid h-7 w-7 shrink-0 place-items-center rounded-[8px] text-[12px]"
          style={{ backgroundColor: `${meta?.accent ?? "#4C8DFF"}1f` }}
          aria-hidden="true"
        >
          {meta?.icon ?? <Cpu size={12} />}
        </span>

        <div className="min-w-0 flex-1">
          <p className="truncate text-[12.5px] font-medium text-slate-100">{desk.name}</p>
          <p className="truncate text-[10.5px] text-slate-500">
            {desk.account_name ?? "аккаунт не привязан"}
          </p>
        </div>

        <span
          className={cn(
            "pill shrink-0 px-1.5 py-[1px] text-[9px] uppercase tracking-wide",
            paused
              ? "bg-white/[0.06] text-slate-500"
              : working
                ? "bg-plasma-500/15 text-plasma-300"
                : errored
                  ? "bg-danger-500/15 text-danger-400"
                  : "bg-white/[0.06] text-slate-400",
          )}
        >
          {DESK_STATUS_LABELS[desk.status]}
        </span>

        <div ref={ref} className="relative shrink-0">
          <button
            type="button"
            onClick={() => setMenuOpen((v) => !v)}
            className="btn-ghost h-5 w-5 p-0"
            aria-label="Действия со столом"
          >
            <ChevronDown size={11} />
          </button>
          <AnimatePresence>
            {menuOpen ? (
              <motion.div
                initial={{ opacity: 0, y: -4 }}
                animate={{ opacity: 1, y: 0 }}
                exit={{ opacity: 0, y: -4 }}
                className="glass absolute right-0 top-6 z-30 w-48 rounded-control p-1"
              >
                <button
                  type="button"
                  onClick={() => {
                    void patchDesk(desk.id, {
                      status: desk.status === "paused" ? "idle" : "paused",
                    });
                    setMenuOpen(false);
                  }}
                  className="flex w-full items-center gap-2 rounded px-2 py-1.5 text-left text-[11px] text-slate-300 hover:bg-white/[0.06]"
                >
                  {desk.status === "paused" ? <Play size={10} /> : <Pause size={10} />}
                  {desk.status === "paused" ? "Возобновить" : "Пауза"}
                </button>
                <button
                  type="button"
                  onClick={() => {
                    void run();
                    setMenuOpen(false);
                  }}
                  className="flex w-full items-center gap-2 rounded px-2 py-1.5 text-left text-[11px] text-slate-300 hover:bg-white/[0.06]"
                >
                  <RefreshCw size={10} /> Запустить сейчас
                </button>
                <div className="my-1 h-px bg-white/[0.06]" />
                <button
                  type="button"
                  onClick={() => {
                    void deleteDesk(desk.id);
                    setMenuOpen(false);
                  }}
                  className="flex w-full items-center gap-2 rounded px-2 py-1.5 text-left text-[11px] text-danger-400 hover:bg-danger-500/10"
                >
                  <Trash2 size={10} /> Удалить стол
                </button>
              </motion.div>
            ) : null}
          </AnimatePresence>
        </div>
      </div>

      {/* Task */}
      <p className="mt-2 line-clamp-2 text-[11px] leading-snug text-slate-400">
        {desk.task ?? <span className="text-slate-600">задача не назначена</span>}
      </p>

      {/* Input kinds */}
      <div className="mt-1.5 flex flex-wrap gap-1">
        {desk.input_kinds.length === 0 ? (
          <span className="text-[9.5px] text-slate-600">входные данные не заданы</span>
        ) : (
          desk.input_kinds.map((kind) => {
            const m = INPUT_KIND_META[kind as InputKind];
            return (
              <span
                key={kind}
                className="rounded bg-plasma-500/[0.08] px-1.5 py-[1px] text-[9.5px] text-plasma-300/80"
              >
                {m?.icon} {m?.label ?? kind}
              </span>
            );
          })
        )}
      </div>

      {/* Stats + actions */}
      <div className="mt-2 flex items-center gap-2 border-t border-white/[0.05] pt-1.5">
        <span className="mono text-[9.5px] text-slate-500">
          {desk.processed_count} обраб.
        </span>
        {desk.queue_depth > 0 ? (
          <span className="pill-live px-1.5 py-[0px] text-[9px]">{desk.queue_depth} в очереди</span>
        ) : null}
        {desk.last_run_at ? (
          <span className="mono text-[9.5px] text-slate-600">{relativeTime(desk.last_run_at)}</span>
        ) : null}

        <button
          type="button"
          onClick={() => void run()}
          disabled={running || paused || !desk.channel_id}
          className="btn-ghost ml-auto h-5 gap-1 px-1.5 text-[9.5px] text-slate-400"
        >
          {running ? <Spinner /> : <Zap size={9} />}
          Запуск
        </button>
      </div>

      {desk.last_error ? (
        <p className="mt-1 line-clamp-2 rounded bg-danger-500/10 px-1.5 py-1 text-[9.5px] leading-snug text-danger-400">
          {desk.last_error}
        </p>
      ) : null}
    </motion.div>
  );
}

function DirectorFeed({
  events,
  desks,
}: {
  events: { id: string; desk_id: string | null; action: string; detail: string | null; created_at: string }[];
  desks: Desk[];
}) {
  if (events.length === 0) {
    return (
      <div className="rounded-control border border-white/[0.05] bg-white/[0.015] px-4 py-5 text-center">
        <p className="text-[11.5px] text-slate-500">
          Директор ещё не получал данных. Запустите стол, чтобы увидеть поток.
        </p>
      </div>
    );
  }

  const actionMeta: Record<string, { icon: string; tone: string; label: string }> = {
    created_client: { icon: "◈", tone: "text-plasma-300", label: "новый клиент" },
    merged_hard_key: { icon: "⚡", tone: "text-amber-300", label: "склейка по ключу" },
    merged_semantic: { icon: "🔗", tone: "text-amber-300", label: "семантическая склейка" },
    skipped_duplicate: { icon: "⊘", tone: "text-slate-500", label: "дубликат" },
    skipped_paused: { icon: "⏸", tone: "text-slate-500", label: "пауза" },
    error: { icon: "⚠", tone: "text-danger-400", label: "ошибка" },
  };

  return (
    <div className="max-h-64 space-y-0.5 overflow-y-auto rounded-control border border-white/[0.05] bg-white/[0.015] p-1.5">
      {events.map((e) => {
        const m = actionMeta[e.action] ?? {
          icon: "•",
          tone: "text-slate-400",
          label: e.action,
        };
        const desk = desks.find((d) => d.id === e.desk_id);
        return (
          <div
            key={e.id}
            className="flex items-start gap-2 rounded px-1.5 py-1 text-[11px] transition-colors hover:bg-white/[0.03]"
          >
            <span className={cn("mt-[1px] shrink-0", m.tone)}>{m.icon}</span>
            <span className="min-w-0 flex-1">
              <span className={cn("font-medium", m.tone)}>{m.label}</span>
              {desk ? <span className="text-slate-500"> · {desk.name}</span> : null}
              {e.detail ? (
                <span className="block truncate text-[10px] text-slate-500">{e.detail}</span>
              ) : null}
            </span>
            <span className="mono shrink-0 text-[9.5px] text-slate-600">
              {formatDateTime(e.created_at).slice(-5)}
            </span>
          </div>
        );
      })}
    </div>
  );
}

function CreateDeskModal({ office, onClose }: { office: Office; onClose: () => void }) {
  const createDesk = useOfficeStore((s) => s.createDesk);
  const channels = useAppStore((s) => s.channels);
  const pushToast = useAppStore((s) => s.pushToast);

  const [name, setName] = React.useState("");
  const [task, setTask] = React.useState("");
  const [channelId, setChannelId] = React.useState<string>("");
  const [kinds, setKinds] = React.useState<InputKind[]>([]);
  const [busy, setBusy] = React.useState(false);
  const [error, setError] = React.useState<string | null>(null);

  // When a channel is picked, preselect its natural input kinds.
  React.useEffect(() => {
    if (!channelId) return;
    const ch = channels.find((c) => c.id === channelId);
    if (!ch) return;
    const natural: InputKind[] =
      ch.channel_type === "gmailcom" || ch.channel_type === "mailru"
        ? ["email"]
        : ["message", "chat"];
    setKinds(natural);
  }, [channelId, channels]);

  React.useEffect(() => {
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [onClose]);

  const toggleKind = (k: InputKind) =>
    setKinds((prev) => (prev.includes(k) ? prev.filter((x) => x !== k) : [...prev, k]));

  const submit = async () => {
    if (!name.trim()) {
      setError("Укажите название стола");
      return;
    }
    setBusy(true);
    setError(null);
    const desk = await createDesk(office.id, {
      name: name.trim(),
      task: task.trim() || undefined,
      channel_id: channelId || undefined,
      input_kinds: kinds,
    });
    setBusy(false);
    if (desk) {
      pushToast({
        kind: "info",
        title: `Стол «${desk.name}» создан`,
        detail: channelId ? "Готов принимать данные" : "Привяжите аккаунт канала",
      });
      onClose();
    } else {
      setError("Не удалось создать стол");
    }
  };

  return (
    <div className="fixed inset-0 z-[75] flex items-center justify-center">
      <motion.div
        initial={{ opacity: 0 }}
        animate={{ opacity: 1 }}
        exit={{ opacity: 0 }}
        className="absolute inset-0 bg-void-950/80 backdrop-blur-sm"
        onClick={onClose}
      />
      <motion.div
        initial={{ opacity: 0, y: 16, scale: 0.97 }}
        animate={{ opacity: 1, y: 0, scale: 1 }}
        exit={{ opacity: 0, y: 16, scale: 0.97 }}
        transition={{ type: "spring", stiffness: 420, damping: 34 }}
        className="deck relative z-10 max-h-[86vh] w-[480px] overflow-y-auto p-5"
        role="dialog"
        aria-modal="true"
        aria-label="Создать стол"
      >
        <div className="mb-4 flex items-center justify-between">
          <div>
            <h2 className="text-[15px] font-semibold text-slate-100">Новый стол</h2>
            <p className="mt-0.5 text-[11px] text-slate-500">
              Офис «{office.name}» · данные уйдут директору
            </p>
          </div>
          <button type="button" onClick={onClose} className="btn-ghost h-6 w-6 p-0" aria-label="Закрыть">
            <X size={14} />
          </button>
        </div>

        <label className="label">Название стола</label>
        <input
          autoFocus
          value={name}
          onChange={(e) => setName(e.target.value)}
          placeholder="Стол заявок"
          className="field mb-3"
        />

        <label className="label">Задача стола</label>
        <textarea
          value={task}
          onChange={(e) => setTask(e.target.value)}
          placeholder="Например: разбирать заявки на сайты и собирать контакты"
          rows={2}
          className="field mb-3 resize-none"
        />

        <label className="label">Аккаунт канала</label>
        <select
          value={channelId}
          onChange={(e) => setChannelId(e.target.value)}
          className="field mb-3"
        >
          <option value="">— без аккаунта —</option>
          {channels.map((c) => (
            <option key={c.id} value={c.id} className="bg-void-800">
              {CHANNEL_META[c.channel_type]?.icon} {c.label} · {c.display_name}
            </option>
          ))}
        </select>

        <label className="label">Входные данные</label>
        <div className="mb-4 flex flex-wrap gap-1.5">
          {(Object.keys(INPUT_KIND_META) as InputKind[]).map((k) => {
            const on = kinds.includes(k);
            const m = INPUT_KIND_META[k];
            return (
              <button
                key={k}
                type="button"
                onClick={() => toggleKind(k)}
                className={cn(
                  "rounded-control border px-2 py-1 text-[10.5px] transition-colors",
                  on
                    ? "border-plasma-500/50 bg-plasma-500/15 text-plasma-200"
                    : "border-white/10 text-slate-400 hover:bg-white/[0.05]",
                )}
              >
                {m.icon} {m.label}
              </button>
            );
          })}
        </div>

        {channels.length === 0 ? (
          <p className="mb-3 rounded border border-amber-500/25 bg-amber-500/[0.06] px-2 py-1.5 text-[10.5px] text-amber-200/85">
            Нет подключённых аккаунтов. Стол можно создать сейчас и привязать канал позже.
          </p>
        ) : null}

        {error ? (
          <p className="mb-3 rounded border border-danger-500/40 bg-danger-500/10 px-2 py-1.5 text-[11px] text-danger-400">
            {error}
          </p>
        ) : null}

        <div className="flex justify-end gap-2">
          <button type="button" className="btn-secondary" onClick={onClose}>
            Отмена
          </button>
          <button type="button" className="btn-accent gap-1.5" onClick={() => void submit()} disabled={busy}>
            {busy ? <Spinner /> : <Plus size={12} />}
            Создать стол
          </button>
        </div>
      </motion.div>
    </div>
  );
}

function DirectorModal({ office, onClose }: { office: Office; onClose: () => void }) {
  const patchDirector = useOfficeStore((s) => s.patchDirector);
  const director: Director | null = office.director;

  const [name, setName] = React.useState(director?.name ?? "Директор");
  const [strategy, setStrategy] = React.useState<string>(
    director?.merge_strategy ?? "hard_keys_then_semantic",
  );
  const [dedupe, setDedupe] = React.useState(director?.dedupe_enabled ?? true);
  const [autocreate, setAutocreate] = React.useState(director?.crm_autocreate ?? true);
  const [instructions, setInstructions] = React.useState(director?.instructions ?? "");
  const [busy, setBusy] = React.useState(false);

  React.useEffect(() => {
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [onClose]);

  const save = async () => {
    setBusy(true);
    await patchDirector(office.id, {
      name,
      merge_strategy: strategy,
      dedupe_enabled: dedupe,
      crm_autocreate: autocreate,
      instructions,
    });
    setBusy(false);
    onClose();
  };

  const strategies = [
    { id: "hard_keys_only", label: "Только жёсткие ключи", hint: "Телефон, e-mail, username. Без AI." },
    { id: "hard_keys_then_semantic", label: "Ключи + семантика", hint: "Сначала ключи, затем AI-склейка." },
    { id: "never", label: "Не склеивать", hint: "Каждое обращение — новый клиент." },
  ];

  return (
    <div className="fixed inset-0 z-[75] flex items-center justify-center">
      <motion.div
        initial={{ opacity: 0 }}
        animate={{ opacity: 1 }}
        exit={{ opacity: 0 }}
        className="absolute inset-0 bg-void-950/80 backdrop-blur-sm"
        onClick={onClose}
      />
      <motion.div
        initial={{ opacity: 0, y: 16, scale: 0.97 }}
        animate={{ opacity: 1, y: 0, scale: 1 }}
        exit={{ opacity: 0, y: 16, scale: 0.97 }}
        transition={{ type: "spring", stiffness: 420, damping: 34 }}
        className="deck relative z-10 max-h-[86vh] w-[480px] overflow-y-auto p-5"
        role="dialog"
        aria-modal="true"
        aria-label="Настройки директора"
      >
        <div className="mb-4 flex items-center justify-between">
          <div>
            <h2 className="text-[15px] font-semibold text-slate-100">Директор офиса</h2>
            <p className="mt-0.5 text-[11px] text-slate-500">
              Управляет склейкой и записью в CRM
            </p>
          </div>
          <button type="button" onClick={onClose} className="btn-ghost h-6 w-6 p-0" aria-label="Закрыть">
            <X size={14} />
          </button>
        </div>

        <label className="label">Имя директора</label>
        <input value={name} onChange={(e) => setName(e.target.value)} className="field mb-3" />

        <label className="label">Стратегия склейки</label>
        <div className="mb-3 space-y-1">
          {strategies.map((s) => (
            <button
              key={s.id}
              type="button"
              onClick={() => setStrategy(s.id)}
              className={cn(
                "w-full rounded-control border px-2.5 py-1.5 text-left transition-colors",
                strategy === s.id
                  ? "border-plasma-500/50 bg-plasma-500/[0.10]"
                  : "border-white/10 hover:bg-white/[0.04]",
              )}
            >
              <span
                className={cn(
                  "block text-[11.5px]",
                  strategy === s.id ? "text-plasma-200" : "text-slate-300",
                )}
              >
                {s.label}
              </span>
              <span className="block text-[10px] text-slate-500">{s.hint}</span>
            </button>
          ))}
        </div>

        <Toggle
          label="Дедупликация"
          hint="Отбрасывать повторные external_message_id"
          checked={dedupe}
          onChange={setDedupe}
        />
        <Toggle
          label="Автосоздание клиентов"
          hint="Если выключено, директор не создаёт новых клиентов"
          checked={autocreate}
          onChange={setAutocreate}
        />

        <label className="label mt-3">Инструкции директору</label>
        <textarea
          value={instructions}
          onChange={(e) => setInstructions(e.target.value)}
          placeholder="Например: склеивать заявки одного юрлица, но не смешивать сайты и ремонт"
          rows={3}
          className="field mb-4 resize-none"
        />

        <div className="flex justify-end gap-2">
          <button type="button" className="btn-secondary" onClick={onClose}>
            Отмена
          </button>
          <button type="button" className="btn-accent gap-1.5" onClick={() => void save()} disabled={busy}>
            {busy ? <Spinner /> : <Gauge size={12} />}
            Сохранить
          </button>
        </div>
      </motion.div>
    </div>
  );
}

function Toggle({
  label,
  hint,
  checked,
  onChange,
}: {
  label: string;
  hint: string;
  checked: boolean;
  onChange: (v: boolean) => void;
}) {
  return (
    <div className="flex items-start justify-between gap-3 py-1.5">
      <div className="min-w-0">
        <p className="text-[11.5px] text-slate-200">{label}</p>
        <p className="text-[10px] leading-snug text-slate-500">{hint}</p>
      </div>
      <button
        type="button"
        role="switch"
        aria-checked={checked}
        aria-label={label}
        onClick={() => onChange(!checked)}
        className={cn(
          "relative mt-0.5 h-4.5 w-8 shrink-0 rounded-full transition-colors",
          checked ? "bg-plasma-500/85 shadow-plasma-glow" : "bg-white/12",
        )}
        style={{ height: 18, width: 32 }}
      >
        <span
          className={cn(
            "absolute top-0.5 h-3.5 w-3.5 rounded-full bg-white transition-transform",
            checked ? "translate-x-[16px]" : "translate-x-0.5",
          )}
        />
      </button>
    </div>
  );
}

export { CHANNEL_ORDER };
