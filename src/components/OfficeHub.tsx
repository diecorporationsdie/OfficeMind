// SPDX-License-Identifier: AGPL-3.0-or-later
// OfficeMind — dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.

import * as React from "react";
import { AnimatePresence, motion } from "framer-motion";
import {
  Activity,
  ChevronRight,
  Layers,
  Plus,
  Radio,
  Users,
  X,
} from "lucide-react";
import { useOfficeStore } from "@/stores/offices";
import { useAppStore } from "@/stores/app";
import type { OfficeSummary } from "@/lib/types";
import {
  DESK_STATUS_LABELS,
  OFFICE_COLORS,
  OFFICE_STATUS_LABELS,
  officeColor,
} from "@/lib/types";
import { cn, plural, relativeTime } from "@/lib/utils";
import { Spinner } from "@/components/ui/primitives";

/**
 * The hub: a centred list of offices as status buttons, with "create office"
 * underneath. This is the primary surface of the futuristic UI.
 */
export function OfficeHub({ onOpened }: { onOpened?: () => void }) {
  const offices = useOfficeStore((s) => s.offices);
  const overview = useOfficeStore((s) => s.overview);
  const loading = useOfficeStore((s) => s.loading);
  const activeOfficeId = useOfficeStore((s) => s.activeOfficeId);
  const openOffice = useOfficeStore((s) => s.openOffice);
  const aiEnabled = useAppStore((s) => s.aiEnabled);

  const [createOpen, setCreateOpen] = React.useState(false);

  const open = async (id: string) => {
    await openOffice(id);
    onOpened?.();
  };

  return (
    <div className="relative flex h-full flex-col overflow-hidden">
      {/* Ambient telemetry strip */}
      <div className="flex shrink-0 items-center gap-4 border-b border-white/[0.05] px-6 py-2">
        <span className="telemetry">OFFICEMIND · ORCHESTRATION GRID</span>
        <span className="flex items-center gap-1.5">
          <span
            className={cn(
              "h-1.5 w-1.5 rounded-full",
              aiEnabled ? "bg-plasma-400 shadow-plasma-glow" : "bg-amber-400",
            )}
          />
          <span className="telemetry">{aiEnabled ? "NEURAL LINK ACTIVE" : "MANUAL MODE"}</span>
        </span>
        <span className="ml-auto flex items-center gap-4">
          <Telemetry label="Офисы" value={overview?.offices ?? offices.length} />
          <Telemetry label="Столы" value={overview?.desks ?? 0} />
          <Telemetry label="В работе" value={overview?.working_desks ?? 0} accent />
          <Telemetry label="Очередь" value={overview?.queue_depth ?? 0} />
        </span>
      </div>

      <div className="min-h-0 flex-1 overflow-y-auto px-6 py-8">
        <div className="mx-auto w-full max-w-3xl">
          <header className="mb-7 text-center">
            <motion.h1
              initial={{ opacity: 0, y: 8 }}
              animate={{ opacity: 1, y: 0 }}
              className="bg-gradient-to-r from-plasma-300 via-white to-flux-300 bg-clip-text text-2xl font-semibold tracking-tight text-transparent"
            >
              Офисы
            </motion.h1>
            <p className="mt-1.5 text-[12.5px] text-slate-500">
              Каждый офис — это Директор и столы, которые собирают и структурируют поток
              данных в единый API.
            </p>
          </header>

          {loading && offices.length === 0 ? (
            <div className="space-y-2.5">
              {Array.from({ length: 3 }).map((_, i) => (
                <div key={i} className="skeleton h-[92px] rounded-card" />
              ))}
            </div>
          ) : offices.length === 0 ? (
            <EmptyOffices onCreate={() => setCreateOpen(true)} />
          ) : (
            <div className="space-y-2.5">
              <AnimatePresence initial={false}>
                {offices.map((office, index) => (
                  <OfficeCard
                    key={office.id}
                    office={office}
                    index={index}
                    active={office.id === activeOfficeId}
                    onOpen={() => void open(office.id)}
                  />
                ))}
              </AnimatePresence>
            </div>
          )}

          {/* The "create new office" button lives under the list, as specified. */}
          <motion.button
            type="button"
            onClick={() => setCreateOpen(true)}
            whileHover={{ scale: 1.006 }}
            whileTap={{ scale: 0.995 }}
            className="group mt-4 flex w-full items-center justify-center gap-2 rounded-card border border-dashed border-plasma-500/25 bg-plasma-500/[0.03] py-3.5 text-[13px] font-medium text-plasma-300/80 transition-colors hover:border-plasma-500/50 hover:bg-plasma-500/[0.07] hover:text-plasma-200"
          >
            <span className="grid h-5 w-5 place-items-center rounded-full border border-plasma-500/40 transition-transform group-hover:rotate-90">
              <Plus size={12} />
            </span>
            Создать новый офис
          </motion.button>
        </div>
      </div>

      <AnimatePresence>
        {createOpen ? <CreateOfficeModal onClose={() => setCreateOpen(false)} /> : null}
      </AnimatePresence>
    </div>
  );
}

function Telemetry({
  label,
  value,
  accent,
}: {
  label: string;
  value: number;
  accent?: boolean;
}) {
  return (
    <span className="flex items-baseline gap-1.5">
      <span className="telemetry">{label}</span>
      <span
        className={cn(
          "font-mono text-[12px] tabular-nums",
          accent ? "text-plasma-300" : "text-slate-300",
        )}
      >
        {value}
      </span>
    </span>
  );
}

function OfficeCard({
  office,
  index,
  active,
  onOpen,
}: {
  office: OfficeSummary;
  index: number;
  active: boolean;
  onOpen: () => void;
}) {
  const tint = officeColor(office.color);
  const paused = office.status === "paused";
  const working = office.status === "working" || office.stats.active_desks > 0;

  return (
    <motion.button
      type="button"
      layout
      initial={{ opacity: 0, y: 10 }}
      animate={{ opacity: 1, y: 0 }}
      exit={{ opacity: 0, scale: 0.98 }}
      transition={{ delay: index * 0.04, type: "spring", stiffness: 420, damping: 34 }}
      onClick={onOpen}
      className={cn(
        "deck group relative flex w-full items-center gap-3.5 px-4 py-3.5 text-left transition-all",
        active ? cn(tint.ring, tint.glow) : "border-white/[0.07] hover:border-white/15",
        paused && "opacity-60",
      )}
    >
      {/* live scanline for working offices */}
      {working && !paused ? <span className="scanline absolute inset-0 rounded-card" /> : null}

      {/* status orb */}
      <span className="relative grid h-10 w-10 shrink-0 place-items-center">
        <span
          className={cn(
            "absolute inset-0 rounded-full border",
            paused ? "border-white/10" : tint.ring,
          )}
        />
        <span
          className={cn(
            "absolute inset-1.5 rounded-full opacity-25 blur-[3px]",
            paused ? "bg-white/10" : tint.dot,
          )}
        />
        <span
          className={cn(
            "relative h-2.5 w-2.5 rounded-full",
            paused ? "bg-slate-600" : cn(tint.dot, working && "animate-plasma-pulse"),
          )}
        />
      </span>

      <span className="min-w-0 flex-1">
        <span className="flex items-center gap-2">
          <span className="truncate text-[14px] font-semibold text-slate-100">{office.name}</span>
          <span
            className={cn(
              "pill shrink-0 px-1.5 py-[1px] text-[9.5px] uppercase tracking-wide",
              paused
                ? "bg-white/[0.06] text-slate-400"
                : working
                  ? "bg-plasma-500/15 text-plasma-300 ring-1 ring-inset ring-plasma-500/30"
                  : "bg-white/[0.06] text-slate-400",
            )}
          >
            {OFFICE_STATUS_LABELS[office.status]}
          </span>
        </span>

        <span className="mt-0.5 flex items-center gap-2.5 text-[11px] text-slate-500">
          <span className="flex items-center gap-1">
            <Layers size={10} />
            {office.stats.desks} {plural(office.stats.desks, "стол", "стола", "столов")}
          </span>
          <span className="flex items-center gap-1">
            <Users size={10} />
            {office.stats.clients} {plural(office.stats.clients, "клиент", "клиента", "клиентов")}
          </span>
          <span className="flex items-center gap-1">
            <Radio size={10} />
            директор: {office.director_name}
          </span>
          {office.stats.new_count > 0 ? (
            <span className="text-amber-400/90">+{office.stats.new_count} новых</span>
          ) : null}
        </span>

        {office.desk_names.length > 0 ? (
          <span className="mt-1 flex flex-wrap gap-1">
            {office.desk_names.slice(0, 4).map((name) => (
              <span
                key={name}
                className="rounded bg-white/[0.04] px-1.5 py-[1px] text-[9.5px] text-slate-500"
              >
                {name}
              </span>
            ))}
            {office.desk_names.length > 4 ? (
              <span className="text-[9.5px] text-slate-600">+{office.desk_names.length - 4}</span>
            ) : null}
          </span>
        ) : null}
      </span>

      {/* right-side stats */}
      <span className="flex shrink-0 items-center gap-3">
        <span className="text-right">
          <span className="block font-mono text-[15px] leading-none tabular-nums text-slate-200">
            {office.stats.applications}
          </span>
          <span className="telemetry mt-1 block">заявок</span>
        </span>
        {office.stats.queue_depth > 0 ? (
          <span className="pill-live px-1.5 py-[1px] text-[9.5px]" title="Очередь к директору">
            {office.stats.queue_depth}
          </span>
        ) : null}
        <ChevronRight
          size={15}
          className="text-slate-600 transition-transform group-hover:translate-x-0.5 group-hover:text-plasma-400"
        />
      </span>
    </motion.button>
  );
}

function EmptyOffices({ onCreate }: { onCreate: () => void }) {
  return (
    <div className="deck flex flex-col items-center px-8 py-12 text-center">
      <div className="relative mb-5 grid h-20 w-20 place-items-center">
        <span className="absolute inset-0 rounded-full border border-plasma-500/20" />
        <span className="absolute inset-2 animate-spin-slow rounded-full border border-dashed border-plasma-500/30" />
        <span className="absolute inset-6 rounded-full bg-plasma-500/10 blur-md" />
        <Activity size={22} className="relative text-plasma-400" />
      </div>
      <p className="text-[14px] font-medium text-slate-200">Пока нет ни одного офиса</p>
      <p className="mt-1.5 max-w-sm text-[12px] leading-relaxed text-slate-500">
        Создайте офис — вместе с ним появится Директор, который будет принимать
        структурированные данные со столов и склеивать их в CRM.
      </p>
      <button type="button" onClick={onCreate} className="btn-accent mt-5 gap-1.5">
        <Plus size={13} /> Создать первый офис
      </button>
    </div>
  );
}

const COLOR_CHOICES = ["plasma", "amber", "flux", "neon"] as const;

function CreateOfficeModal({ onClose }: { onClose: () => void }) {
  const createOffice = useOfficeStore((s) => s.createOffice);
  const pushToast = useAppStore((s) => s.pushToast);

  const [name, setName] = React.useState("");
  const [description, setDescription] = React.useState("");
  const [color, setColor] = React.useState<string>("plasma");
  const [busy, setBusy] = React.useState(false);
  const [error, setError] = React.useState<string | null>(null);

  React.useEffect(() => {
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [onClose]);

  const submit = async () => {
    if (!name.trim()) {
      setError("Укажите название офиса");
      return;
    }
    setBusy(true);
    setError(null);
    const office = await createOffice({
      name: name.trim(),
      description: description.trim() || undefined,
      color,
    });
    setBusy(false);
    if (office) {
      pushToast({
        kind: "info",
        title: `Офис «${office.name}» создан`,
        detail: "Директор готов принимать данные со столов",
      });
      onClose();
    } else {
      setError("Не удалось создать офис");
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
        className="deck relative z-10 w-[440px] p-5"
        role="dialog"
        aria-modal="true"
        aria-label="Создать офис"
      >
        <div className="mb-4 flex items-center justify-between">
          <div>
            <h2 className="text-[15px] font-semibold text-slate-100">Новый офис</h2>
            <p className="mt-0.5 text-[11px] text-slate-500">
              Вместе с офисом создаётся его Директор
            </p>
          </div>
          <button type="button" onClick={onClose} className="btn-ghost h-6 w-6 p-0" aria-label="Закрыть">
            <X size={14} />
          </button>
        </div>

        <label className="label">Название</label>
        <input
          autoFocus
          value={name}
          onChange={(e) => setName(e.target.value)}
          onKeyDown={(e) => e.key === "Enter" && void submit()}
          placeholder="Офис продаж"
          className="field mb-3"
        />

        <label className="label">Назначение</label>
        <textarea
          value={description}
          onChange={(e) => setDescription(e.target.value)}
          placeholder="Например: заявки на сайты и рекламу"
          rows={2}
          className="field mb-3 resize-none"
        />

        <label className="label">Акцент</label>
        <div className="mb-4 flex gap-2">
          {COLOR_CHOICES.map((c) => {
            const tint = OFFICE_COLORS[c];
            return (
              <button
                key={c}
                type="button"
                onClick={() => setColor(c)}
                className={cn(
                  "flex flex-1 items-center justify-center gap-1.5 rounded-control border py-1.5 text-[10.5px] transition-all",
                  color === c
                    ? cn(tint.ring, "bg-white/[0.06]", tint.text)
                    : "border-white/10 text-slate-500 hover:bg-white/[0.04]",
                )}
              >
                <span className={cn("h-2 w-2 rounded-full", tint.dot)} />
                {c}
              </button>
            );
          })}
        </div>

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
            Создать офис
          </button>
        </div>
      </motion.div>
    </div>
  );
}

/** Compact office switcher shown in the top bar of the workspace. */
export function OfficeSwitcher({ onOpenHub }: { onOpenHub: () => void }) {
  const offices = useOfficeStore((s) => s.offices);
  const activeId = useOfficeStore((s) => s.activeOfficeId);
  const active = useOfficeStore((s) => s.activeOffice);
  const openOffice = useOfficeStore((s) => s.openOffice);
  const [open, setOpen] = React.useState(false);
  const ref = React.useRef<HTMLDivElement>(null);

  React.useEffect(() => {
    if (!open) return;
    const onDoc = (e: MouseEvent) => {
      if (ref.current && !ref.current.contains(e.target as Node)) setOpen(false);
    };
    document.addEventListener("mousedown", onDoc);
    return () => document.removeEventListener("mousedown", onDoc);
  }, [open]);

  if (offices.length === 0) return null;
  const tint = officeColor(active?.color ?? "plasma");

  return (
    <div ref={ref} className="relative">
      <button
        type="button"
        onClick={() => setOpen((v) => !v)}
        className="btn-ghost h-7 gap-1.5 px-2 text-[11.5px]"
      >
        <span className={cn("h-1.5 w-1.5 rounded-full", tint.dot)} />
        <span className="max-w-[140px] truncate text-slate-200">
          {active?.name ?? "Выберите офис"}
        </span>
        {active ? (
          <span className="telemetry">{DESK_STATUS_LABELS[active.status === "paused" ? "paused" : "working"]}</span>
        ) : null}
      </button>

      <AnimatePresence>
        {open ? (
          <motion.div
            initial={{ opacity: 0, y: -4, scale: 0.98 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: -4, scale: 0.98 }}
            transition={{ duration: 0.12 }}
            className="glass absolute left-0 top-9 z-40 w-64 rounded-control p-1"
          >
            {offices.map((o) => {
              const t = officeColor(o.color);
              return (
                <button
                  key={o.id}
                  type="button"
                  onClick={() => {
                    void openOffice(o.id);
                    setOpen(false);
                  }}
                  className={cn(
                    "flex w-full items-center gap-2 rounded px-2 py-1.5 text-left text-[11.5px] transition-colors",
                    o.id === activeId
                      ? "bg-plasma-500/10 text-plasma-200"
                      : "text-slate-300 hover:bg-white/[0.06]",
                  )}
                >
                  <span className={cn("h-1.5 w-1.5 shrink-0 rounded-full", t.dot)} />
                  <span className="min-w-0 flex-1 truncate">{o.name}</span>
                  <span className="mono text-[9.5px] text-slate-500">{o.stats.desks} ст.</span>
                </button>
              );
            })}
            <div className="my-1 h-px bg-white/[0.06]" />
            <button
              type="button"
              onClick={() => {
                onOpenHub();
                setOpen(false);
              }}
              className="flex w-full items-center gap-2 rounded px-2 py-1.5 text-left text-[11.5px] text-slate-400 hover:bg-white/[0.06] hover:text-slate-200"
            >
              <Layers size={11} /> Все офисы
            </button>
          </motion.div>
        ) : null}
      </AnimatePresence>
    </div>
  );
}

/** Small helper so the hub can show a "last activity" line. */
export function lastActivity(iso: string | null): string {
  return iso ? relativeTime(iso) : "—";
}

export { OFFICE_STATUS_LABELS };
