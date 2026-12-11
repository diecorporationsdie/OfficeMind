// SPDX-License-Identifier: AGPL-3.0-or-later
// OfficeMind — dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.

import * as React from "react";
import { AnimatePresence, motion } from "framer-motion";
import {
  AlertTriangle,
  Archive,
  ArrowUpRight,
  Building2,
  CalendarDays,
  ChevronDown,
  CircleUser,
  Clock3,
  Mail,
  MapPin,
  Phone,
  RotateCcw,
  Sparkles,
  User,
  X,
} from "lucide-react";
import { api } from "@/lib/api";
import { useAppStore } from "@/stores/app";
import type { Application, Client, ClientDetail } from "@/lib/types";
import { CHANNEL_META, STATUS_LABELS } from "@/lib/types";
import { avatarTint, cn, formatDateTime, initials, plural } from "@/lib/utils";
import { Badge, EmptyState, Skeleton } from "@/components/ui/primitives";
import { ReplyComposer } from "@/components/ReplyComposer";

type Tab = "applications" | "thread" | "notes" | "ai";

/** §4.2.2 — the client card. */
export function ClientCard() {
  const detail = useAppStore((s) => s.clientDetail);
  const loading = useAppStore((s) => s.loadingDetail);
  const selectedId = useAppStore((s) => s.selectedClientId);
  const reloadClient = useAppStore((s) => s.reloadClient);

  const [tab, setTab] = React.useState<Tab>("applications");
  const [sourcesOpen, setSourcesOpen] = React.useState(false);
  const [showProps, setShowProps] = React.useState(true);

  React.useEffect(() => {
    setTab("applications");
    setSourcesOpen(false);
  }, [selectedId]);

  if (!selectedId) {
    return (
      <div className="flex h-full flex-1 items-center justify-center">
        <EmptyState
          icon="spark"
          title="Выберите клиента"
          description="Слева — список клиентов. Откройте карточку, чтобы увидеть все заявки, исходники и ответить в тот же канал."
        />
      </div>
    );
  }

  if (loading || !detail) {
    return (
      <div className="flex-1 space-y-3 p-5">
        <div className="flex items-center gap-3">
          <Skeleton className="h-12 w-12 rounded-full" />
          <div className="space-y-2">
            <Skeleton className="h-4 w-48" />
            <Skeleton className="h-3 w-32" />
          </div>
        </div>
        <Skeleton className="h-24 w-full" />
        <Skeleton className="h-40 w-full" />
      </div>
    );
  }

  const { client, applications, merge_log } = detail;

  return (
    <div className="flex h-full flex-1 flex-col overflow-hidden">
      <ClientHeader client={client} onToggleProps={() => setShowProps((v) => !v)} />

      {/* §4.2.2 — merged banner */}
      {client.is_merged ? (
        <MergedBanner
          client={client}
          mergeLog={merge_log}
          onShowSources={() => setSourcesOpen(true)}
        />
      ) : null}

      <div className="flex min-h-0 flex-1">
        <div className="flex min-w-0 flex-1 flex-col">
          <Tabs tab={tab} setTab={setTab} count={applications.length} />

          <div className="min-h-0 flex-1 overflow-y-auto px-4 py-3">
            {tab === "applications" ? (
              <ApplicationsTab applications={applications} onChanged={reloadClient} />
            ) : null}
            {tab === "thread" ? <ThreadTab applications={applications} /> : null}
            {tab === "notes" ? <NotesTab client={client} /> : null}
            {tab === "ai" ? <AiTab applications={applications} /> : null}
          </div>
        </div>

        <AnimatePresence initial={false}>
          {showProps ? (
            <motion.aside
              initial={{ width: 0, opacity: 0 }}
              animate={{ width: 248, opacity: 1 }}
              exit={{ width: 0, opacity: 0 }}
              transition={{ type: "spring", stiffness: 420, damping: 38 }}
              className="shrink-0 overflow-hidden border-l border-white/[0.06]"
            >
              <PropertiesPanel client={client} onChanged={reloadClient} />
            </motion.aside>
          ) : null}
        </AnimatePresence>
      </div>

      <AnimatePresence>
        {sourcesOpen ? (
          <SourcesModal
            applications={applications}
            onClose={() => setSourcesOpen(false)}
          />
        ) : null}
      </AnimatePresence>
    </div>
  );
}

function ClientHeader({ client, onToggleProps }: { client: Client; onToggleProps: () => void }) {
  const [editing, setEditing] = React.useState(false);
  const [name, setName] = React.useState(client.name);
  const reload = useAppStore((s) => s.reloadClient);
  const pushToast = useAppStore((s) => s.pushToast);

  React.useEffect(() => setName(client.name), [client.name, client.id]);

  const save = async () => {
    const trimmed = name.trim();
    setEditing(false);
    if (!trimmed || trimmed === client.name) {
      setName(client.name);
      return;
    }
    try {
      await api.patchClient(client.id, { name: trimmed });
      await reload();
    } catch (e) {
      pushToast({
        kind: "error",
        title: "Не удалось переименовать",
        detail: e instanceof Error ? e.message : String(e),
      });
      setName(client.name);
    }
  };

  return (
    <div className="shrink-0 border-b border-white/[0.06] px-4 pb-2.5 pt-3">
      <div className="flex items-start gap-3">
        <div
          className={cn(
            "grid h-11 w-11 shrink-0 place-items-center rounded-full bg-gradient-to-br text-sm font-semibold",
            avatarTint(client.id),
          )}
        >
          {initials(client.name)}
        </div>

        <div className="min-w-0 flex-1">
          {editing ? (
            <input
              autoFocus
              value={name}
              onChange={(e) => setName(e.target.value)}
              onBlur={() => void save()}
              onKeyDown={(e) => {
                if (e.key === "Enter") void save();
                if (e.key === "Escape") {
                  setName(client.name);
                  setEditing(false);
                }
              }}
              className="w-full rounded border border-amber-500/50 bg-graphite-900/80 px-1.5 py-0.5 text-lg font-semibold text-white focus:outline-none"
            />
          ) : (
            <button
              type="button"
              onClick={() => setEditing(true)}
              className="group flex items-center gap-1.5 text-left"
              title="Нажмите, чтобы переименовать"
            >
              <h1 className="truncate text-lg font-semibold tracking-tight text-white">
                {client.name}
              </h1>
              <span className="opacity-0 transition-opacity group-hover:opacity-100">
                <ArrowUpRight size={13} className="text-slate-500" />
              </span>
            </button>
          )}

          <div className="mt-1 flex flex-wrap items-center gap-1.5">
            {client.channel_types.map((type) => (
              <span
                key={type}
                className="pill bg-white/[0.05] text-slate-300 ring-1 ring-inset ring-white/10"
                title={CHANNEL_META[type]?.label ?? type}
              >
                {CHANNEL_META[type]?.icon} {CHANNEL_META[type]?.label ?? type}
              </span>
            ))}
            <Badge
              tone={
                client.status === "new"
                  ? "new"
                  : client.status === "archive"
                    ? "archive"
                    : "neutral"
              }
            >
              {STATUS_LABELS[client.status]}
            </Badge>
            {client.priority === "high" ? <Badge tone="danger">🔥 высокий</Badge> : null}
            {client.is_merged ? (
              <Badge tone="merged">⚡ {client.merged_channels.length}</Badge>
            ) : null}
            <span className="mono text-[10.5px] text-slate-500">
              {client.app_count} {plural(client.app_count, "заявка", "заявки", "заявок")}
            </span>
          </div>

          {client.tags.length > 0 ? (
            <div className="mt-1 flex flex-wrap gap-1">
              {client.tags.map((tag) => (
                <span
                  key={tag}
                  className="rounded bg-neon-500/10 px-1.5 py-[1px] text-[10px] text-neon-400"
                >
                  #{tag}
                </span>
              ))}
            </div>
          ) : null}
        </div>

        <div className="flex shrink-0 items-center gap-1">
          <button
            type="button"
            onClick={onToggleProps}
            className="btn-ghost h-7 px-2 text-[11px]"
            title="Свойства"
          >
            Свойства
          </button>
        </div>
      </div>
    </div>
  );
}

function MergedBanner({
  client,
  mergeLog,
  onShowSources,
}: {
  client: Client;
  mergeLog: ClientDetail["merge_log"];
  onShowSources: () => void;
}) {
  const labels = client.merged_channels
    .map((c) => CHANNEL_META[c as keyof typeof CHANNEL_META]?.label ?? c)
    .join(" + ");
  const reason = mergeLog[0]?.reason;

  return (
    <motion.div
      initial={{ opacity: 0, y: -6 }}
      animate={{ opacity: 1, y: 0 }}
      className="mx-4 mt-2.5 flex items-start gap-2.5 rounded-control border border-amber-500/35 bg-gradient-to-r from-amber-500/[0.12] to-amber-500/[0.03] px-3 py-2"
    >
      <span className="text-base leading-none" aria-hidden="true">
        ⚡
      </span>
      <div className="min-w-0 flex-1">
        <p className="text-[12.5px] font-medium text-amber-200">
          Объединённая заявка — склеена из {client.merged_channels.length || client.app_count}{" "}
          обращений{labels ? ` (${labels})` : ""}.
        </p>
        <p className="mt-0.5 text-[11px] leading-snug text-amber-200/70">
          Все исходные сообщения сохранены.
          {reason ? ` Причина: ${reason}` : ""}
        </p>
      </div>
      <button
        type="button"
        onClick={onShowSources}
        className="shrink-0 rounded border border-amber-500/40 bg-amber-500/15 px-2 py-1 text-[11px] font-medium text-amber-200 transition-colors hover:bg-amber-500/25"
      >
        Показать исходники
      </button>
    </motion.div>
  );
}

function Tabs({ tab, setTab, count }: { tab: Tab; setTab: (t: Tab) => void; count: number }) {
  const tabs: { id: Tab; label: string }[] = [
    { id: "applications", label: `Заявки (${count})` },
    { id: "thread", label: "Переписка" },
    { id: "notes", label: "Заметки" },
    { id: "ai", label: "История AI" },
  ];

  return (
    <div className="flex shrink-0 items-center gap-1 border-b border-white/[0.06] px-3">
      {tabs.map((t) => (
        <button
          key={t.id}
          type="button"
          onClick={() => setTab(t.id)}
          className={cn(
            "relative px-2.5 py-2 text-xs font-medium transition-colors",
            tab === t.id ? "text-amber-300" : "text-slate-400 hover:text-slate-200",
          )}
        >
          {t.label}
          {tab === t.id ? (
            <motion.span
              layoutId="tab-underline"
              className="absolute inset-x-1 -bottom-px h-[2px] rounded-full bg-amber-400"
            />
          ) : null}
        </button>
      ))}
    </div>
  );
}

function ApplicationsTab({
  applications,
  onChanged,
}: {
  applications: Application[];
  onChanged: () => Promise<void>;
}) {
  const [composerFor, setComposerFor] = React.useState<string | null>(null);
  const pushToast = useAppStore((s) => s.pushToast);

  if (applications.length === 0) {
    return (
      <EmptyState
        title="Заявок пока нет"
        description="Как только из канала придёт сообщение, заявка появится здесь."
      />
    );
  }

  const setNovelty = async (app: Application, kind: "new" | "historical") => {
    try {
      await api.setNovelty(app.id, kind);
      await onChanged();
      pushToast({
        kind: "info",
        title: kind === "new" ? "Помечено как новое" : "Помечено как архивное",
        detail: app.summary ?? app.raw_text.slice(0, 60),
      });
    } catch (e) {
      pushToast({
        kind: "error",
        title: "Не удалось изменить метку",
        detail: e instanceof Error ? e.message : String(e),
      });
    }
  };

  return (
    <div className="space-y-2">
      {applications.map((app) => (
        <ApplicationCard
          key={app.id}
          app={app}
          composerOpen={composerFor === app.id}
          onToggleComposer={() =>
            setComposerFor((cur) => (cur === app.id ? null : app.id))
          }
          onNovelty={(kind) => void setNovelty(app, kind)}
          onChanged={onChanged}
        />
      ))}
    </div>
  );
}

function ApplicationCard({
  app,
  composerOpen,
  onToggleComposer,
  onNovelty,
  onChanged,
}: {
  app: Application;
  composerOpen: boolean;
  onToggleComposer: () => void;
  onNovelty: (kind: "new" | "historical") => void;
  onChanged: () => Promise<void>;
}) {
  const meta = CHANNEL_META[app.channel_type];
  const [menuOpen, setMenuOpen] = React.useState(false);

  return (
    <motion.article
      layout
      className={cn(
        "glass-panel overflow-hidden transition-colors",
        app.is_historical ? "opacity-80" : "",
      )}
    >
      <div className="px-3 py-2.5">
        <div className="flex items-center gap-1.5">
          <span
            className="grid h-5 w-5 place-items-center rounded text-[11px]"
            style={{ backgroundColor: `${meta?.accent ?? "#666"}22` }}
            aria-hidden="true"
          >
            {meta?.icon ?? "💬"}
          </span>
          <span className="text-[11.5px] font-medium text-slate-300">{app.channel_label}</span>
          <span className="mono text-[10.5px] text-slate-500">
            {app.sender_handle ?? app.recipient}
          </span>

          <span className="ml-auto flex items-center gap-1.5">
            {/* §5.5 — novelty pill */}
            {app.is_historical ? (
              <span className="pill-archive">📦 Архив</span>
            ) : (
              <span className="pill-new">🆕 Новое</span>
            )}
            {app.is_part_of_merge ? (
              <span className="pill-merged" title="Вошла в объединённую заявку">
                🔗
              </span>
            ) : null}
            <span className="mono text-[10px] text-slate-500">
              {formatDateTime(app.created_at)}
            </span>
          </span>
        </div>

        <p className="mt-2 whitespace-pre-wrap break-words text-[13px] leading-relaxed text-slate-200">
          {app.raw_text}
        </p>

        {app.summary && app.summary !== app.raw_text ? (
          <p className="mt-1.5 rounded border-l-2 border-amber-500/40 bg-amber-500/[0.05] py-1 pl-2 text-[11.5px] leading-snug text-amber-200/80">
            {app.summary}
          </p>
        ) : null}

        <div className="mt-2 flex flex-wrap items-center gap-1.5">
          {app.category ? (
            <span className="pill bg-white/[0.05] text-slate-400">{app.category}</span>
          ) : null}
          {app.urgency === "high" ? <Badge tone="danger">срочно</Badge> : null}
          {app.ai_confidence != null ? (
            <span className="mono text-[10px] text-slate-500">
              AI {Math.round(app.ai_confidence * 100)}%
            </span>
          ) : null}
          <Badge>{STATUS_LABELS[app.status]}</Badge>
          {app.is_manual ? <Badge>вручную</Badge> : null}

          <span className="ml-auto flex items-center gap-1">
            <div className="relative">
              <button
                type="button"
                onClick={() => setMenuOpen((v) => !v)}
                className="btn-ghost h-6 px-1.5 text-[11px] text-slate-400"
                aria-label="Действия с заявкой"
              >
                ⋯
              </button>
              <AnimatePresence>
                {menuOpen ? (
                  <motion.div
                    initial={{ opacity: 0, y: -4 }}
                    animate={{ opacity: 1, y: 0 }}
                    exit={{ opacity: 0, y: -4 }}
                    className="glass absolute bottom-7 right-0 z-30 w-56 rounded-control p-1"
                  >
                    <button
                      type="button"
                      onClick={() => {
                        onNovelty(app.is_historical ? "new" : "historical");
                        setMenuOpen(false);
                      }}
                      className="flex w-full items-center gap-2 rounded px-2 py-1.5 text-left text-xs text-slate-300 hover:bg-white/[0.06]"
                    >
                      {app.is_historical ? <Sparkles size={12} /> : <Archive size={12} />}
                      {app.is_historical ? "Пометить как новое" : "Пометить как архивное"}
                    </button>
                    <button
                      type="button"
                      onClick={() => {
                        void api
                          .patchApplication(app.id, {
                            status: app.status === "answered" ? "new" : "answered",
                          })
                          .then(onChanged);
                        setMenuOpen(false);
                      }}
                      className="flex w-full items-center gap-2 rounded px-2 py-1.5 text-left text-xs text-slate-300 hover:bg-white/[0.06]"
                    >
                      <RotateCcw size={12} />
                      {app.status === "answered" ? "Вернуть в новые" : "Отметить «Отвечено»"}
                    </button>
                  </motion.div>
                ) : null}
              </AnimatePresence>
            </div>

            <button
              type="button"
              onClick={onToggleComposer}
              className="btn-secondary h-6 gap-1 px-2 text-[11px]"
              title="Ответить в тот же аккаунт и канал"
            >
              ↩ Ответить
            </button>
          </span>
        </div>

        {/* optimistic + sent messages */}
        {app.outgoing.length > 0 ? (
          <div className="mt-2 space-y-1 border-t border-white/[0.05] pt-2">
            {app.outgoing.map((msg) => (
              <div key={msg.id} className="flex items-start gap-1.5 text-[11.5px]">
                <span aria-hidden="true">
                  {msg.status === "sent" ? "✅" : msg.status === "failed" ? "❌" : "🕓"}
                </span>
                <span
                  className={cn(
                    "min-w-0 flex-1 whitespace-pre-wrap break-words",
                    msg.status === "failed" ? "text-danger-400" : "text-slate-300",
                  )}
                >
                  {msg.body}
                </span>
                {msg.status === "failed" ? (
                  <button
                    type="button"
                    onClick={() => void api.retryReply(msg.id).then(onChanged)}
                    className="shrink-0 text-[10.5px] font-medium text-amber-400 hover:text-amber-300"
                  >
                    Повторить
                  </button>
                ) : (
                  <span className="mono shrink-0 text-[10px] text-slate-500">
                    {msg.sent_at ? formatDateTime(msg.sent_at).slice(-5) : ""}
                  </span>
                )}
              </div>
            ))}
          </div>
        ) : null}
      </div>

      <AnimatePresence>
        {composerOpen ? (
          <ReplyComposer
            applicationId={app.id}
            onClose={onToggleComposer}
            onSent={onChanged}
          />
        ) : null}
      </AnimatePresence>
    </motion.article>
  );
}

/** §5.5 — the conversation feed with the «Точка старта» timeline divider. */
function ThreadTab({ applications }: { applications: Application[] }) {
  const baseline = useAppStore((s) => {
    const client = s.clientDetail?.client;
    if (!client) return null;
    const channel = s.channels.find((c) => client.channel_types.includes(c.channel_type));
    return channel?.baseline_ts ?? null;
  });

  const sorted = React.useMemo(
    () =>
      [...applications].sort(
        (a, b) => new Date(a.created_at).getTime() - new Date(b.created_at).getTime(),
      ),
    [applications],
  );

  if (sorted.length === 0) {
    return <EmptyState title="Переписки пока нет" />;
  }

  const baselineTime = baseline ? new Date(baseline).getTime() : null;

  return (
    <div className="space-y-1.5">
      {sorted.map((app) => {
        const isAfterBaseline =
          baselineTime != null && new Date(app.created_at).getTime() > baselineTime;
        return (
          <React.Fragment key={app.id}>
            {baselineTime != null && !isAfterBaseline && app.is_historical ? (
              <BaselineDivider key={`divider-${app.id}`} iso={baseline} />
            ) : null}
            <div
              className={cn(
                "rounded-control px-2.5 py-2",
                app.is_historical
                  ? "bg-white/[0.02] opacity-70"
                  : "border border-amber-500/20 bg-amber-500/[0.04]",
              )}
            >
              <div className="flex items-center gap-1.5">
                <span className="text-[11px]">{CHANNEL_META[app.channel_type]?.icon}</span>
                <span className="text-[11px] text-slate-400">
                  {app.sender_name ?? app.sender_handle ?? "—"}
                </span>
                {app.is_historical ? (
                  <span className="pill-archive ml-auto">📦</span>
                ) : (
                  <span className="pill-new ml-auto">🆕</span>
                )}
                <span className="mono text-[10px] text-slate-500">
                  {formatDateTime(app.created_at)}
                </span>
              </div>
              <p className="mt-1 whitespace-pre-wrap break-words text-[12.5px] leading-relaxed text-slate-200">
                {app.raw_text}
              </p>
              {app.outgoing.map((msg) => (
                <p
                  key={msg.id}
                  className="mt-1 rounded bg-neon-500/[0.08] px-2 py-1 text-[12px] text-neon-400"
                >
                  → {msg.body}
                </p>
              ))}
            </div>
          </React.Fragment>
        );
      })}
    </div>
  );
}

function BaselineDivider({ iso }: { iso: string | null }) {
  return (
    <div className="flex items-center gap-2 py-1.5">
      <span className="h-px flex-1 bg-gradient-to-r from-transparent via-amber-500/40 to-amber-500/40" />
      <span className="mono shrink-0 text-[10px] text-amber-400/80">
        Точка старта OfficeMind · {formatDateTime(iso)}
      </span>
      <span className="h-px flex-1 bg-gradient-to-l from-transparent via-amber-500/40 to-amber-500/40" />
    </div>
  );
}

function NotesTab({ client }: { client: Client }) {
  const [note, setNote] = React.useState("");
  const pushToast = useAppStore((s) => s.pushToast);
  const reload = useAppStore((s) => s.reloadClient);

  const save = async () => {
    const trimmed = note.trim();
    if (!trimmed) return;
    try {
      const tags = Array.from(new Set([...client.tags, trimmed.slice(0, 24)]));
      await api.patchClient(client.id, { tags });
      setNote("");
      await reload();
      pushToast({ kind: "info", title: "Заметка сохранена как тег" });
    } catch (e) {
      pushToast({
        kind: "error",
        title: "Не удалось сохранить заметку",
        detail: e instanceof Error ? e.message : String(e),
      });
    }
  };

  return (
    <div>
      <textarea
        value={note}
        onChange={(e) => setNote(e.target.value)}
        placeholder="Заметка о клиенте — сохранится как тег…"
        className="field min-h-[88px] resize-y"
      />
      <div className="mt-2 flex items-center gap-2">
        <button type="button" className="btn-accent" onClick={() => void save()} disabled={!note.trim()}>
          Сохранить заметку
        </button>
        <span className="text-[11px] text-slate-500">Заметки хранятся локально в CRM.</span>
      </div>

      {client.tags.length > 0 ? (
        <div className="mt-4">
          <p className="label">Теги</p>
          <div className="flex flex-wrap gap-1.5">
            {client.tags.map((tag) => (
              <span
                key={tag}
                className="pill bg-neon-500/10 text-neon-400 ring-1 ring-inset ring-neon-500/20"
              >
                #{tag}
              </span>
            ))}
          </div>
        </div>
      ) : null}
    </div>
  );
}

function AiTab({ applications }: { applications: Application[] }) {
  const aiEnabled = useAppStore((s) => s.aiEnabled);
  const [log, setLog] = React.useState<Record<string, unknown>[]>([]);
  const [loading, setLoading] = React.useState(false);
  const first = applications[0];

  React.useEffect(() => {
    if (!first) return;
    setLoading(true);
    api
      .applicationAiLog(first.id)
      .then((rows) => setLog(rows as unknown as Record<string, unknown>[]))
      .catch(() => setLog([]))
      .finally(() => setLoading(false));
  }, [first?.id]);

  if (!aiEnabled) {
    return (
      <EmptyState
        icon="spark"
        title="AI не подключён"
        description="В ручном режиме классификация идёт по эвристикам. Подключите DeepSeek, чтобы увидеть историю AI-разметки."
      />
    );
  }

  if (loading) return <Skeleton className="h-32 w-full" />;
  if (log.length === 0) {
    return <EmptyState icon="spark" title="История AI пуста" description="Здесь появятся ответы модели по этой заявке." />;
  }

  return (
    <div className="space-y-1.5">
      {log.map((entry, i) => (
        <div key={i} className="rounded-control border border-white/[0.06] bg-white/[0.02] p-2">
          <div className="flex items-center gap-2">
            <Badge tone={entry.ok ? "success" : "danger"}>
              {String(entry.stage ?? "ai")}
            </Badge>
            <span className="mono text-[10px] text-slate-500">
              {String(entry.created_at ?? "")}
            </span>
          </div>
          <pre className="mono mt-1.5 max-h-40 overflow-auto whitespace-pre-wrap break-words text-[10.5px] leading-snug text-slate-400">
            {JSON.stringify(entry.response ?? entry.error ?? {}, null, 2)}
          </pre>
        </div>
      ))}
    </div>
  );
}

function PropertiesPanel({ client, onChanged }: { client: Client; onChanged: () => Promise<void> }) {
  const [saving, setSaving] = React.useState(false);
  const pushToast = useAppStore((s) => s.pushToast);

  const update = async (patch: Record<string, unknown>) => {
    setSaving(true);
    try {
      await api.patchClient(client.id, patch);
      await onChanged();
    } catch (e) {
      pushToast({
        kind: "error",
        title: "Не удалось сохранить",
        detail: e instanceof Error ? e.message : String(e),
      });
    } finally {
      setSaving(false);
    }
  };

  const rows: { icon: React.ReactNode; label: string; value: string | null; mono?: boolean }[] = [
    { icon: <Phone size={11} />, label: "Телефон", value: client.phone_masked, mono: true },
    { icon: <Mail size={11} />, label: "E-mail", value: client.email_masked, mono: true },
    { icon: <Building2 size={11} />, label: "Компания", value: client.company },
    { icon: <MapPin size={11} />, label: "Город", value: client.city },
    { icon: <User size={11} />, label: "Ответственный", value: client.responsible },
    { icon: <CircleUser size={11} />, label: "Источник", value: client.source },
    { icon: <CalendarDays size={11} />, label: "Создан", value: formatDateTime(client.created_at), mono: true },
    { icon: <Clock3 size={11} />, label: "Активность", value: formatDateTime(client.last_activity), mono: true },
  ];

  return (
    <div className="h-full overflow-y-auto p-3">
      <p className="label">Свойства</p>

      <div className="space-y-1.5">
        {rows.map((row) => (
          <div key={row.label} className="flex items-start gap-1.5">
            <span className="mt-[3px] text-slate-600">{row.icon}</span>
            <div className="min-w-0 flex-1">
              <p className="text-[10px] uppercase tracking-wide text-slate-500">{row.label}</p>
              <p
                className={cn(
                  "truncate text-[11.5px] text-slate-300",
                  row.mono && "font-mono",
                  !row.value && "text-slate-600",
                )}
                title={row.value ?? undefined}
              >
                {row.value ?? "—"}
              </p>
            </div>
          </div>
        ))}
      </div>

      <div className="mt-3 space-y-2">
        <div>
          <p className="label">Статус</p>
          <div className="relative">
            <select
              value={client.status}
              disabled={saving}
              onChange={(e) => void update({ status: e.target.value })}
              className="field appearance-none pr-7 text-[11.5px]"
            >
              {(Object.keys(STATUS_LABELS) as (keyof typeof STATUS_LABELS)[]).map((key) => (
                <option key={key} value={key} className="bg-graphite-800">
                  {STATUS_LABELS[key]}
                </option>
              ))}
            </select>
            <ChevronDown
              size={12}
              className="pointer-events-none absolute right-2 top-1/2 -translate-y-1/2 text-slate-500"
            />
          </div>
        </div>

        <div>
          <p className="label">Приоритет</p>
          <div className="flex gap-1">
            {(["low", "normal", "high"] as const).map((p) => (
              <button
                key={p}
                type="button"
                disabled={saving}
                onClick={() => void update({ priority: p })}
                className={cn(
                  "flex-1 rounded-control border px-1 py-1 text-[10.5px] transition-colors",
                  client.priority === p
                    ? "border-amber-500/50 bg-amber-500/15 text-amber-200"
                    : "border-white/10 text-slate-400 hover:bg-white/[0.05]",
                )}
              >
                {p === "low" ? "низкий" : p === "normal" ? "обычный" : "высокий"}
              </button>
            ))}
          </div>
        </div>

        <div className="pt-1">
          <p className="label">Теги</p>
          <TagEditor client={client} onChanged={onChanged} />
        </div>
      </div>
    </div>
  );
}

function TagEditor({ client, onChanged }: { client: Client; onChanged: () => Promise<void> }) {
  const [value, setValue] = React.useState("");
  const pushToast = useAppStore((s) => s.pushToast);

  const add = async () => {
    const tag = value.trim().replace(/^#/, "");
    if (!tag) return;
    try {
      await api.patchClient(client.id, { tags: Array.from(new Set([...client.tags, tag])) });
      setValue("");
      await onChanged();
    } catch (e) {
      pushToast({
        kind: "error",
        title: "Не удалось добавить тег",
        detail: e instanceof Error ? e.message : String(e),
      });
    }
  };

  return (
    <div>
      <div className="mb-1 flex flex-wrap gap-1">
        {client.tags.map((tag) => (
          <button
            key={tag}
            type="button"
            title="Удалить тег"
            onClick={() => {
              void api
                .patchClient(client.id, { tags: client.tags.filter((t) => t !== tag) })
                .then(onChanged);
            }}
            className="group inline-flex items-center gap-0.5 rounded bg-neon-500/10 px-1.5 py-[1px] text-[10px] text-neon-400 hover:bg-danger-500/15 hover:text-danger-400"
          >
            #{tag}
            <X size={9} className="opacity-50 group-hover:opacity-100" />
          </button>
        ))}
      </div>
      <div className="flex gap-1">
        <input
          value={value}
          onChange={(e) => setValue(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter") void add();
          }}
          placeholder="новый тег"
          className="field px-2 py-1 text-[11px]"
        />
        <button type="button" onClick={() => void add()} className="btn-ghost h-7 w-7 p-0">
          +
        </button>
      </div>
    </div>
  );
}

function SourcesModal({
  applications,
  onClose,
}: {
  applications: Application[];
  onClose: () => void;
}) {
  const [sources, setSources] = React.useState<Record<string, unknown>[]>([]);
  const [loading, setLoading] = React.useState(true);

  React.useEffect(() => {
    let cancelled = false;
    setLoading(true);
    Promise.all(
      applications.map((a) => api.applicationSources(a.id).catch(() => [])),
    )
      .then((all) => {
        if (cancelled) return;
        setSources(all.flat() as Record<string, unknown>[]);
      })
      .finally(() => !cancelled && setLoading(false));
    return () => {
      cancelled = true;
    };
  }, [applications]);

  React.useEffect(() => {
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [onClose]);

  return (
    <div className="fixed inset-0 z-[70] flex items-center justify-center">
      <motion.div
        initial={{ opacity: 0 }}
        animate={{ opacity: 1 }}
        exit={{ opacity: 0 }}
        className="absolute inset-0 bg-black/60"
        onClick={onClose}
      />
      <motion.div
        initial={{ opacity: 0, y: 12, scale: 0.98 }}
        animate={{ opacity: 1, y: 0, scale: 1 }}
        exit={{ opacity: 0, y: 12, scale: 0.98 }}
        className="glass relative z-10 max-h-[80vh] w-[560px] overflow-y-auto rounded-card p-4"
        role="dialog"
        aria-modal="true"
      >
        <div className="mb-3 flex items-center justify-between">
          <h2 className="text-sm font-semibold text-slate-100">
            ⚡ Исходники объединённой заявки
          </h2>
          <button type="button" onClick={onClose} className="btn-ghost h-6 w-6 p-0" aria-label="Закрыть">
            ✕
          </button>
        </div>

        {loading ? (
          <Skeleton className="h-24 w-full" />
        ) : sources.length === 0 ? (
          <EmptyState title="Исходники не найдены" />
        ) : (
          <ol className="relative space-y-2.5 border-l border-white/10 pl-4">
            {sources.map((src, i) => {
              const channel = String(src.channel ?? "");
              const meta = CHANNEL_META[channel as keyof typeof CHANNEL_META];
              return (
                <li key={i} className="relative">
                  <span className="absolute -left-[21px] top-1.5 h-2 w-2 rounded-full bg-amber-400 shadow-amber-glow" />
                  <div className="flex items-center gap-1.5">
                    <span className="text-[11px]">{meta?.icon ?? "•"}</span>
                    <span className="text-[11px] font-medium text-slate-300">
                      {meta?.label ?? channel}
                    </span>
                    <span className="mono text-[10px] text-slate-500">
                      {formatDateTime(String(src.timestamp ?? ""))}
                    </span>
                    {src.is_historical ? (
                      <span className="pill-archive ml-auto">📦</span>
                    ) : (
                      <span className="pill-new ml-auto">🆕</span>
                    )}
                  </div>
                  <p className="mt-0.5 text-[11px] text-slate-500">
                    {String(src.sender_name ?? "")}{" "}
                    <span className="mono">{String(src.sender_handle ?? "")}</span>
                  </p>
                  <p className="mt-1 whitespace-pre-wrap break-words rounded bg-white/[0.03] px-2 py-1.5 text-[12px] leading-snug text-slate-300">
                    {String(src.body ?? "")}
                  </p>
                </li>
              );
            })}
          </ol>
        )}
      </motion.div>
    </div>
  );
}

/** Error banner used by the composer (§6.3). */
export function ErrorBanner({
  message,
  onRetry,
  onReconnect,
}: {
  message: string;
  onRetry?: () => void;
  onReconnect?: () => void;
}) {
  return (
    <div className="flex items-start gap-2 rounded-control border border-danger-500/40 bg-danger-500/10 px-2.5 py-1.5">
      <AlertTriangle size={13} className="mt-[1px] shrink-0 text-danger-400" />
      <p className="min-w-0 flex-1 text-[11.5px] leading-snug text-danger-400">{message}</p>
      {onRetry ? (
        <button
          type="button"
          onClick={onRetry}
          className="shrink-0 text-[11px] font-medium text-amber-400 hover:text-amber-300"
        >
          Повторить
        </button>
      ) : null}
      {onReconnect ? (
        <button
          type="button"
          onClick={onReconnect}
          className="shrink-0 text-[11px] font-medium text-amber-400 hover:text-amber-300"
        >
          Переподключить
        </button>
      ) : null}
    </div>
  );
}
