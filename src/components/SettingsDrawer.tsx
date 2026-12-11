// SPDX-License-Identifier: AGPL-3.0-or-later
// OfficeMind — dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.

import * as React from "react";
import { AnimatePresence, motion } from "framer-motion";
import {
  Check,
  Copy,
  Database,
  Eye,
  EyeOff,
  ExternalLink,
  KeyRound,
  Loader2,
  RefreshCw,
  Shield,
  Trash2,
  X,
} from "lucide-react";
import { api } from "@/lib/api";
import { useAppStore } from "@/stores/app";
import type { AiSettings, AppSettings, StorageInfo, SyncState } from "@/lib/types";
import { cn, formatBytes, formatDateTime } from "@/lib/utils";
import { SectionTitle, Spinner, Switch } from "@/components/ui/primitives";

const SECTIONS = [
  { id: "ai", label: "AI" },
  { id: "sync", label: "Синхронизация" },
  { id: "replies", label: "Ответы" },
  { id: "channels", label: "Каналы" },
  { id: "data", label: "Данные" },
  { id: "appearance", label: "Вид" },
  { id: "about", label: "О программе" },
] as const;

type SectionId = (typeof SECTIONS)[number]["id"];

/** §11 — the right-hand settings drawer. */
export function SettingsDrawer() {
  const open = useAppStore((s) => s.settingsOpen);
  const section = useAppStore((s) => s.settingsSection) as SectionId;
  const close = useAppStore((s) => s.closeSettings);
  const openSettings = useAppStore((s) => s.openSettings);

  React.useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") close();
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [open, close]);

  return (
    <AnimatePresence>
      {open ? (
        <>
          <motion.div
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            className="fixed inset-0 z-[65] bg-black/50"
            onClick={close}
          />
          <motion.aside
            initial={{ x: 460, opacity: 0.6 }}
            animate={{ x: 0, opacity: 1 }}
            exit={{ x: 460, opacity: 0 }}
            transition={{ type: "spring", stiffness: 380, damping: 36 }}
            className="fixed right-0 top-0 z-[66] flex h-full w-[460px] flex-col border-l border-white/[0.08] bg-graphite-850/95 backdrop-blur-glass"
            role="dialog"
            aria-modal="true"
            aria-label="Настройки"
          >
            <div className="flex h-[52px] shrink-0 items-center justify-between border-b border-white/[0.06] px-4">
              <h2 className="text-sm font-semibold text-slate-100">Настройки</h2>
              <button type="button" onClick={close} className="btn-ghost h-7 w-7 p-0" aria-label="Закрыть">
                <X size={15} />
              </button>
            </div>

            <div className="flex min-h-0 flex-1">
              <nav className="w-[150px] shrink-0 border-r border-white/[0.06] py-2">
                {SECTIONS.map((s) => (
                  <button
                    key={s.id}
                    type="button"
                    onClick={() => openSettings(s.id)}
                    className={cn(
                      "block w-full px-3.5 py-1.5 text-left text-[12.5px] transition-colors",
                      section === s.id
                        ? "border-r-2 border-amber-400 bg-amber-500/[0.08] font-medium text-amber-300"
                        : "text-slate-400 hover:bg-white/[0.04] hover:text-slate-200",
                    )}
                  >
                    {s.label}
                  </button>
                ))}
              </nav>

              <div className="min-w-0 flex-1 overflow-y-auto px-4 py-3">
                {section === "ai" ? <AiSection /> : null}
                {section === "sync" ? <SyncSection /> : null}
                {section === "replies" ? <RepliesSection /> : null}
                {section === "channels" ? <ChannelsSection /> : null}
                {section === "data" ? <DataSection /> : null}
                {section === "appearance" ? <AppearanceSection /> : null}
                {section === "about" ? <AboutSection /> : null}
              </div>
            </div>
          </motion.aside>
        </>
      ) : null}
    </AnimatePresence>
  );
}

function useSettings() {
  const settings = useAppStore((s) => s.settings);
  const applySettings = useAppStore((s) => s.applySettings);
  const pushToast = useAppStore((s) => s.pushToast);
  const [saving, setSaving] = React.useState(false);

  const save = React.useCallback(
    async (patch: Partial<AppSettings>) => {
      if (!settings) return;
      const next = { ...settings, ...patch } as AppSettings;
      setSaving(true);
      try {
        const res = await api.putSettings(next);
        applySettings(res.settings);
      } catch (e) {
        pushToast({
          kind: "error",
          title: "Настройки не сохранены",
          detail: e instanceof Error ? e.message : String(e),
        });
      } finally {
        setSaving(false);
      }
    },
    [settings, applySettings, pushToast],
  );

  return { settings, save, saving };
}

function AiSection() {
  const { settings, save, saving } = useSettings();
  const aiEnabled = useAppStore((s) => s.aiEnabled);
  const aiKeyMasked = useAppStore((s) => s.aiKeyMasked);
  const setAiState = useAppStore((s) => s.setAiState);
  const pushToast = useAppStore((s) => s.pushToast);

  const [key, setKey] = React.useState("");
  const [reveal, setReveal] = React.useState(false);
  const [testing, setTesting] = React.useState(false);
  const [testResult, setTestResult] = React.useState<{ ok: boolean; text: string } | null>(null);

  if (!settings) return null;
  const ai = settings.ai;

  const saveKey = async () => {
    if (!key.trim()) return;
    try {
      const res = await api.setAiKey(key.trim());
      setAiState(res.ai_enabled, res.masked);
      setKey("");
      setTestResult(null);
      pushToast({
        kind: "info",
        title: res.ai_enabled ? "DeepSeek подключён" : "Ключ сохранён",
        detail: res.ai_enabled
          ? "Доступны авто-классификация и семантическая склейка"
          : "Проверьте ключ",
      });
    } catch (e) {
      pushToast({
        kind: "error",
        title: "Не удалось сохранить ключ",
        detail: e instanceof Error ? e.message : String(e),
      });
    }
  };

  const testKey = async () => {
    setTesting(true);
    setTestResult(null);
    try {
      const res = await api.testAiKey(key.trim() || undefined);
      setTestResult({
        ok: res.ok,
        text: res.ok
          ? `Ключ рабочий · модель ${res.model ?? ai.model} · ответ «${res.reply ?? "ok"}»`
          : res.error ?? "Ключ не прошёл проверку",
      });
    } catch (e) {
      setTestResult({
        ok: false,
        text: e instanceof Error ? e.message : String(e),
      });
    } finally {
      setTesting(false);
    }
  };

  const removeKey = async () => {
    await api.deleteAiKey();
    setAiState(false, null);
    setTestResult(null);
    pushToast({ kind: "info", title: "DeepSeek отключён", detail: "Активен ручной режим" });
  };

  const patchAi = (patch: Partial<AiSettings>) => void save({ ai: { ...ai, ...patch } });

  return (
    <div>
      <SectionTitle hint="Ключ хранится в Windows Credential Manager, не в файлах проекта.">
        DeepSeek
      </SectionTitle>

      <div
        className={cn(
          "mb-3 rounded-control border px-2.5 py-2 text-[11.5px]",
          aiEnabled
            ? "border-success-500/30 bg-success-500/[0.07] text-success-400"
            : "border-amber-500/30 bg-amber-500/[0.07] text-amber-300",
        )}
      >
        {aiEnabled ? "🟢 AI подключён — авто-классификация и семантическая склейка." : "🟡 Ручной режим активен. Ручной ответ работает в полном объёме."}
      </div>

      <label className="label">API key DeepSeek</label>
      <div className="relative mb-1.5">
        <KeyRound
          size={13}
          className="pointer-events-none absolute left-2.5 top-1/2 -translate-y-1/2 text-slate-500"
        />
        <input
          type={reveal ? "text" : "password"}
          value={key}
          onChange={(e) => setKey(e.target.value)}
          placeholder={aiKeyMasked ?? "sk-…"}
          className="field pl-8 pr-9 font-mono text-[12px]"
          spellCheck={false}
        />
        <button
          type="button"
          onClick={() => setReveal((v) => !v)}
          className="absolute right-2 top-1/2 -translate-y-1/2 text-slate-500 hover:text-slate-300"
          aria-label={reveal ? "Скрыть ключ" : "Показать ключ"}
        >
          {reveal ? <EyeOff size={14} /> : <Eye size={14} />}
        </button>
      </div>

      <div className="mb-3 flex flex-wrap gap-1.5">
        <button type="button" className="btn-accent" onClick={() => void saveKey()} disabled={!key.trim()}>
          Сохранить
        </button>
        <button
          type="button"
          className="btn-secondary gap-1"
          onClick={() => void testKey()}
          disabled={testing}
        >
          {testing ? <Spinner /> : <RefreshCw size={12} />}
          Проверить ключ
        </button>
        {aiKeyMasked ? (
          <button type="button" className="btn-danger gap-1" onClick={() => void removeKey()}>
            <Trash2 size={12} /> Удалить
          </button>
        ) : null}
      </div>

      {testResult ? (
        <p
          className={cn(
            "mb-3 rounded-control border px-2 py-1.5 text-[11px] leading-snug",
            testResult.ok
              ? "border-success-500/30 bg-success-500/10 text-success-400"
              : "border-danger-500/40 bg-danger-500/10 text-danger-400",
          )}
        >
          {testResult.text}
        </p>
      ) : null}

      <div className="divider my-3" />

      <div className="space-y-2.5">
        <div>
          <label className="label">Модель</label>
          <select
            value={ai.model}
            onChange={(e) => patchAi({ model: e.target.value as AiSettings["model"] })}
            className="field"
            disabled={saving}
          >
            <option value="deepseek-chat" className="bg-graphite-800">
              deepseek-chat — быстрая, для классификации
            </option>
            <option value="deepseek-reasoner" className="bg-graphite-800">
              deepseek-reasoner — рассуждающая, дороже
            </option>
          </select>
        </div>

        <Slider
          label="Температура"
          value={ai.temperature}
          min={0}
          max={1.5}
          step={0.1}
          onChange={(v) => patchAi({ temperature: v })}
          format={(v) => v.toFixed(1)}
        />
        <Slider
          label="Порог автоклейки"
          value={ai.auto_merge_threshold}
          min={0.55}
          max={0.95}
          step={0.01}
          onChange={(v) => patchAi({ auto_merge_threshold: v })}
          format={(v) => v.toFixed(2)}
          hint="≥ этого значения заявки склеиваются автоматически"
        />
        <Slider
          label="Порог «мягкого дубля»"
          value={ai.soft_merge_threshold}
          min={0.3}
          max={0.8}
          step={0.01}
          onChange={(v) => patchAi({ soft_merge_threshold: v })}
          format={(v) => v.toFixed(2)}
          hint="между порогами показывается чип «Похоже на дубль»"
        />

        <div>
          <label className="label">Таймаут запроса, сек</label>
          <input
            type="number"
            min={5}
            max={300}
            value={ai.timeout_secs}
            onChange={(e) => patchAi({ timeout_secs: Number(e.target.value) || 45 })}
            className="field"
          />
        </div>
      </div>

      <div className="divider my-3" />

      <Switch
        label="Автосклейка дублей"
        description="Склеивать заявки одного клиента автоматически"
        checked={settings.auto_merge}
        onChange={(v) => void save({ auto_merge: v })}
      />
      <Switch
        label="Автоответ клиентам"
        description="Выключено по умолчанию. Требует явного включения и whitelist каналов; архивные сообщения никогда не авто-отвечаются"
        checked={settings.auto_reply}
        onChange={(v) => void save({ auto_reply: v })}
      />
    </div>
  );
}

function Slider({
  label,
  value,
  min,
  max,
  step,
  onChange,
  format,
  hint,
}: {
  label: string;
  value: number;
  min: number;
  max: number;
  step: number;
  onChange: (v: number) => void;
  format: (v: number) => string;
  hint?: string;
}) {
  return (
    <div>
      <div className="mb-1 flex items-center justify-between">
        <label className="text-[12px] text-slate-300">{label}</label>
        <span className="mono text-[11px] text-amber-400">{format(value)}</span>
      </div>
      <input
        type="range"
        min={min}
        max={max}
        step={step}
        value={value}
        onChange={(e) => onChange(Number(e.target.value))}
        className="h-1.5 w-full cursor-pointer appearance-none rounded-full bg-white/10 accent-amber-500"
      />
      {hint ? <p className="mt-0.5 text-[10.5px] leading-snug text-slate-500">{hint}</p> : null}
    </div>
  );
}

function SyncSection() {
  const { settings, save } = useSettings();
  const syncStates = useAppStore((s) => s.syncStates);
  const refreshSyncStates = useAppStore((s) => s.refreshSyncStates);
  const refreshChannels = useAppStore((s) => s.refreshChannels);
  const loadClients = useAppStore((s) => s.loadClients);
  const pushToast = useAppStore((s) => s.pushToast);
  const aiEnabled = useAppStore((s) => s.aiEnabled);
  const [busy, setBusy] = React.useState<string | null>(null);

  React.useEffect(() => {
    void refreshSyncStates();
  }, [refreshSyncStates]);

  if (!settings) return null;

  const shift = async () => {
    setBusy("shift");
    try {
      const res = await api.shiftBaseline();
      await Promise.all([refreshSyncStates(), refreshChannels(), loadClients({ reset: true })]);
      pushToast({
        kind: "info",
        title: "Точка старта сдвинута",
        detail: `Аккаунтов: ${res.shifted}. Всё накопленное стало архивом.`,
      });
    } catch (e) {
      pushToast({
        kind: "error",
        title: "Не удалось сдвинуть точку старта",
        detail: e instanceof Error ? e.message : String(e),
      });
    } finally {
      setBusy(null);
    }
  };

  const reprocess = async () => {
    setBusy("reprocess");
    try {
      const res = await api.reprocessWithAi();
      await loadClients({ reset: true });
      pushToast({
        kind: "info",
        title: "Пересборка с AI завершена",
        detail: `Обновлено: ${res.updated}, ошибок: ${res.failed}`,
      });
    } catch (e) {
      pushToast({
        kind: "error",
        title: "Пересборка недоступна",
        detail: e instanceof Error ? e.message : String(e),
      });
    } finally {
      setBusy(null);
    }
  };

  return (
    <div>
      <SectionTitle hint="Точка старта отделяет старые (архивные) сообщения от новых.">
        Синхронизация
      </SectionTitle>

      <div className="mb-3">
        <label className="label">Глубина архива</label>
        <div className="flex gap-1">
          {[7, 30, 90, 0].map((d) => (
            <button
              key={d}
              type="button"
              onClick={() => void save({ archive_depth_days: d })}
              className={cn(
                "flex-1 rounded-control border py-1 text-[11px] transition-colors",
                settings.archive_depth_days === d
                  ? "border-amber-500/50 bg-amber-500/15 text-amber-200"
                  : "border-white/10 text-slate-400 hover:bg-white/[0.05]",
              )}
            >
              {d === 0 ? "всё" : `${d} дн`}
            </button>
          ))}
        </div>
        <p className="mt-1 text-[10.5px] leading-snug text-slate-500">
          Старше глубины не загружается, кроме тредов с новым сообщением — их контекст грузится
          целиком и помечается архивным.
        </p>
      </div>

      <div className="space-y-1.5">
        {syncStates.length === 0 ? (
          <p className="text-[11.5px] text-slate-500">Нет подключённых аккаунтов.</p>
        ) : (
          syncStates.map((s) => <SyncRow key={s.channel_id} state={s} />)
        )}
      </div>

      <div className="divider my-3" />

      <div className="flex flex-col gap-1.5">
        <button
          type="button"
          className="btn-secondary justify-start gap-1.5"
          onClick={() => void shift()}
          disabled={busy !== null}
        >
          {busy === "shift" ? <Spinner /> : <RefreshCw size={12} />}
          Сдвинуть точку старта в сейчас
        </button>
        <button
          type="button"
          className="btn-secondary justify-start gap-1.5"
          onClick={() => void reprocess()}
          disabled={busy !== null || !aiEnabled}
          title={aiEnabled ? undefined : "Доступно только при подключённом DeepSeek"}
        >
          {busy === "reprocess" ? <Loader2 size={12} className="animate-spin" /> : <RefreshCw size={12} />}
          Пересобрать с AI
        </button>
      </div>
    </div>
  );
}

function SyncRow({ state }: { state: SyncState }) {
  return (
    <div className="rounded-control border border-white/[0.06] bg-white/[0.02] px-2 py-1.5">
      <div className="flex items-center gap-1.5">
        <span className="truncate text-[11.5px] text-slate-300">{state.display_name || state.channel_type}</span>
        {state.first_sync_done ? (
          <span className="pill bg-success-500/15 text-success-400">sync ok</span>
        ) : (
          <span className="pill bg-amber-500/15 text-amber-300">первый sync</span>
        )}
        <span className="mono ml-auto text-[10px] text-slate-500">
          {state.new_count} новых · {state.archive_count} арх.
        </span>
      </div>
      <p className="mono mt-0.5 text-[10px] text-slate-500">
        старт: {formatDateTime(state.baseline_ts)}
      </p>
    </div>
  );
}

function RepliesSection() {
  const { settings, save } = useSettings();
  if (!settings) return null;

  return (
    <div>
      <SectionTitle hint="Ответ всегда уходит в тот же аккаунт и канал, откуда пришло сообщение.">
        Ответы
      </SectionTitle>

      <Switch
        label="Автосохранение черновиков"
        description="Текст сохраняется в БД и восстанавливается при открытии"
        checked={settings.autosave_drafts}
        onChange={(v) => void save({ autosave_drafts: v })}
      />
      <Switch
        label="Автопереводить заявку в «Отвечено»"
        description="После успешной отправки ответа"
        checked={settings.auto_mark_answered}
        onChange={(v) => void save({ auto_mark_answered: v })}
      />
      <Switch
        label="Автоответы AI"
        description="Выключено. Требует opt-in и whitelist каналов; архивные сообщения никогда не авто-отвечаются"
        checked={settings.auto_reply}
        onChange={(v) => void save({ auto_reply: v })}
      />

      {settings.auto_reply ? (
        <div className="mt-2 rounded-control border border-white/[0.06] p-2">
          <p className="label">Whitelist каналов для автоответов</p>
          <div className="flex flex-wrap gap-1">
            {(["telegram", "gmailcom", "mailru", "whatsapp", "max"] as const).map((ch) => {
              const on = settings.auto_reply_channels.includes(ch);
              return (
                <button
                  key={ch}
                  type="button"
                  onClick={() =>
                    void save({
                      auto_reply_channels: on
                        ? settings.auto_reply_channels.filter((c) => c !== ch)
                        : [...settings.auto_reply_channels, ch],
                    })
                  }
                  className={cn(
                    "rounded border px-1.5 py-0.5 text-[10.5px] transition-colors",
                    on
                      ? "border-amber-500/50 bg-amber-500/15 text-amber-200"
                      : "border-white/10 text-slate-400 hover:bg-white/[0.05]",
                  )}
                >
                  {on ? <Check size={9} className="mr-0.5 inline" /> : null}
                  {ch}
                </button>
              );
            })}
          </div>
        </div>
      ) : null}
    </div>
  );
}

function ChannelsSection() {
  const { settings, save } = useSettings();
  const channels = useAppStore((s) => s.channels);
  const refreshChannels = useAppStore((s) => s.refreshChannels);
  const pushToast = useAppStore((s) => s.pushToast);
  if (!settings) return null;

  return (
    <div>
      <SectionTitle hint="Интервалы опроса, тихие часы и отключение аккаунтов.">Каналы</SectionTitle>

      <div className="mb-3">
        <label className="label">Интервал опроса, сек</label>
        <input
          type="number"
          min={15}
          max={3600}
          value={settings.poll_interval_secs}
          onChange={(e) => void save({ poll_interval_secs: Number(e.target.value) || 60 })}
          className="field"
        />
      </div>

      <div className="mb-3">
        <div className="mb-1 flex items-center justify-between">
          <label className="text-[12px] text-slate-300">Тихие часы</label>
          <button
            type="button"
            onClick={() =>
              void save({
                quiet_hours: settings.quiet_hours ? null : ["22:00", "08:00"],
              })
            }
            className="text-[10.5px] text-amber-400 hover:text-amber-300"
          >
            {settings.quiet_hours ? "выключить" : "включить"}
          </button>
        </div>
        {settings.quiet_hours ? (
          <div className="flex items-center gap-1.5">
            <input
              type="time"
              value={settings.quiet_hours[0]}
              onChange={(e) =>
                void save({ quiet_hours: [e.target.value, settings.quiet_hours![1]] })
              }
              className="field"
            />
            <span className="text-slate-500">—</span>
            <input
              type="time"
              value={settings.quiet_hours[1]}
              onChange={(e) =>
                void save({ quiet_hours: [settings.quiet_hours![0], e.target.value] })
              }
              className="field"
            />
          </div>
        ) : (
          <p className="text-[10.5px] text-slate-500">Уведомления и сканирование не ограничены.</p>
        )}
      </div>

      <div className="divider my-3" />

      <p className="label">Аккаунты</p>
      <div className="space-y-1">
        {channels.length === 0 ? (
          <p className="text-[11.5px] text-slate-500">Аккаунтов пока нет.</p>
        ) : (
          channels.map((ch) => (
            <div
              key={ch.id}
              className="flex items-center gap-1.5 rounded-control border border-white/[0.06] px-2 py-1.5"
            >
              <span className="text-[11px]">{ch.icon}</span>
              <span className="min-w-0 flex-1 truncate text-[11.5px] text-slate-300">
                {ch.display_name}
              </span>
              <button
                type="button"
                onClick={() => {
                  void api
                    .patchChannel(ch.id, { is_active: !ch.is_active })
                    .then(() => refreshChannels())
                    .catch(() =>
                      pushToast({ kind: "error", title: "Не удалось изменить аккаунт" }),
                    );
                }}
                className={cn(
                  "rounded px-1.5 py-0.5 text-[10px] transition-colors",
                  ch.is_active
                    ? "bg-success-500/15 text-success-400"
                    : "bg-white/[0.06] text-slate-500",
                )}
              >
                {ch.is_active ? "вкл" : "выкл"}
              </button>
            </div>
          ))
        )}
      </div>
    </div>
  );
}

function DataSection() {
  const accountsDir = useAppStore((s) => s.accountsDir);
  const dbPath = useAppStore((s) => s.dbPath);
  const pushToast = useAppStore((s) => s.pushToast);
  const bootstrap = useAppStore((s) => s.bootstrap);
  const [info, setInfo] = React.useState<StorageInfo | null>(null);
  const [busy, setBusy] = React.useState<string | null>(null);
  const [copied, setCopied] = React.useState(false);

  React.useEffect(() => {
    api
      .storageInfo()
      .then(setInfo)
      .catch(() => undefined);
  }, []);

  const exportCrm = async (format: "json" | "csv") => {
    setBusy(format);
    try {
      const data = await api.exportCrm(format);
      const blob = new Blob([data], {
        type: format === "csv" ? "text/csv;charset=utf-8" : "application/json;charset=utf-8",
      });
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = `officemind-crm.${format}`;
      a.click();
      URL.revokeObjectURL(url);
      pushToast({ kind: "info", title: `CRM выгружена в ${format.toUpperCase()}` });
    } catch (e) {
      pushToast({
        kind: "error",
        title: "Не удалось выгрузить",
        detail: e instanceof Error ? e.message : String(e),
      });
    } finally {
      setBusy(null);
    }
  };

  const clearCache = async () => {
    setBusy("cache");
    try {
      await api.clearCache();
      const fresh = await api.storageInfo();
      setInfo(fresh);
      pushToast({ kind: "info", title: "Кэш очищен" });
    } finally {
      setBusy(null);
    }
  };

  const eraseAll = async () => {
    if (!window.confirm("Стереть все данные: БД, accounts/ и ключи в Credential Manager?")) return;
    setBusy("erase");
    try {
      await api.eraseAll();
      await bootstrap();
      const fresh = await api.storageInfo();
      setInfo(fresh);
      pushToast({ kind: "info", title: "Все данные стёрты" });
    } catch (e) {
      pushToast({
        kind: "error",
        title: "Не удалось стереть данные",
        detail: e instanceof Error ? e.message : String(e),
      });
    } finally {
      setBusy(null);
    }
  };

  const copyPath = async (value: string) => {
    try {
      await navigator.clipboard.writeText(value);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1400);
    } catch {
      /* ignore */
    }
  };

  return (
    <div>
      <SectionTitle hint="Все данные хранятся локально, облачных синхронизаций нет.">Данные</SectionTitle>

      <div className="space-y-1.5">
        <PathRow label="accounts/" value={info?.accounts_dir ?? accountsDir} onCopy={copyPath} />
        <PathRow label="База данных" value={info?.db_path ?? dbPath} onCopy={copyPath} />
      </div>

      <div className="mt-2 flex gap-2">
        <div className="flex-1 rounded-control border border-white/[0.06] bg-white/[0.02] px-2 py-1.5">
          <p className="text-[10px] uppercase tracking-wide text-slate-500">Размер БД</p>
          <p className="mono text-[12px] text-slate-200">{formatBytes(info?.db_size ?? 0)}</p>
        </div>
        <div className="flex-1 rounded-control border border-white/[0.06] bg-white/[0.02] px-2 py-1.5">
          <p className="text-[10px] uppercase tracking-wide text-slate-500">accounts/</p>
          <p className="mono text-[12px] text-slate-200">{formatBytes(info?.accounts_size ?? 0)}</p>
        </div>
      </div>

      <div className="divider my-3" />

      <div className="flex flex-col gap-1.5">
        <button
          type="button"
          className="btn-secondary justify-start gap-1.5"
          onClick={() => void exportCrm("json")}
          disabled={busy !== null}
        >
          {busy === "json" ? <Spinner /> : <Database size={12} />} Экспорт CRM в JSON
        </button>
        <button
          type="button"
          className="btn-secondary justify-start gap-1.5"
          onClick={() => void exportCrm("csv")}
          disabled={busy !== null}
        >
          {busy === "csv" ? <Spinner /> : <Database size={12} />} Экспорт CRM в CSV
        </button>
        <button
          type="button"
          className="btn-secondary justify-start gap-1.5"
          onClick={() => void clearCache()}
          disabled={busy !== null}
        >
          {busy === "cache" ? <Spinner /> : <Trash2 size={12} />} Очистить кэш
        </button>
        <button
          type="button"
          className="btn-danger justify-start gap-1.5"
          onClick={() => void eraseAll()}
          disabled={busy !== null}
        >
          {busy === "erase" ? <Spinner /> : <Trash2 size={12} />} Стереть все данные
        </button>
      </div>

      {copied ? (
        <p className="mt-2 flex items-center gap-1 text-[10.5px] text-success-400">
          <Copy size={10} /> путь скопирован
        </p>
      ) : null}
    </div>
  );
}

function PathRow({
  label,
  value,
  onCopy,
}: {
  label: string;
  value: string;
  onCopy: (v: string) => void;
}) {
  return (
    <div className="rounded-control border border-white/[0.06] bg-white/[0.02] px-2 py-1.5">
      <p className="text-[10px] uppercase tracking-wide text-slate-500">{label}</p>
      <div className="flex items-center gap-1">
        <p className="mono min-w-0 flex-1 break-all text-[10.5px] text-slate-300">{value || "—"}</p>
        <button
          type="button"
          onClick={() => onCopy(value)}
          className="shrink-0 text-slate-500 hover:text-slate-300"
          aria-label="Скопировать путь"
        >
          <Copy size={11} />
        </button>
      </div>
    </div>
  );
}

function AppearanceSection() {
  const { settings, save } = useSettings();
  if (!settings) return null;

  return (
    <div>
      <SectionTitle hint="Тёмная тема — рекомендованная; светлая сохраняет ту же типографику.">
        Вид
      </SectionTitle>

      <div className="mb-3">
        <label className="label">Тема</label>
        <div className="flex gap-1">
          {[
            { id: "dark", label: "Тёмная" },
            { id: "light", label: "Светлая" },
            { id: "system", label: "Системная" },
          ].map((t) => (
            <button
              key={t.id}
              type="button"
              onClick={() => void save({ theme: t.id })}
              className={cn(
                "flex-1 rounded-control border py-1 text-[11px] transition-colors",
                settings.theme === t.id
                  ? "border-amber-500/50 bg-amber-500/15 text-amber-200"
                  : "border-white/10 text-slate-400 hover:bg-white/[0.05]",
              )}
            >
              {t.label}
            </button>
          ))}
        </div>
      </div>

      <div className="mb-3">
        <label className="label">Плотность списка</label>
        <div className="flex gap-1">
          {[
            { id: "comfortable", label: "Комфортная" },
            { id: "compact", label: "Компактная" },
          ].map((d) => (
            <button
              key={d.id}
              type="button"
              onClick={() => void save({ density: d.id })}
              className={cn(
                "flex-1 rounded-control border py-1 text-[11px] transition-colors",
                settings.density === d.id
                  ? "border-amber-500/50 bg-amber-500/15 text-amber-200"
                  : "border-white/10 text-slate-400 hover:bg-white/[0.05]",
              )}
            >
              {d.label}
            </button>
          ))}
        </div>
      </div>

      <div className="mb-3">
        <label className="label">Язык</label>
        <div className="flex gap-1">
          {[
            { id: "ru", label: "RU" },
            { id: "en", label: "EN" },
          ].map((l) => (
            <button
              key={l.id}
              type="button"
              onClick={() => void save({ locale: l.id })}
              className={cn(
                "flex-1 rounded-control border py-1 text-[11px] transition-colors",
                settings.locale === l.id
                  ? "border-amber-500/50 bg-amber-500/15 text-amber-200"
                  : "border-white/10 text-slate-400 hover:bg-white/[0.05]",
              )}
            >
              {l.label}
            </button>
          ))}
        </div>
      </div>

      <Switch
        label="Маскировать контакты"
        description="Телефоны и e-mail показываются частично (рекомендуется)"
        checked={settings.masking_enabled}
        onChange={(v) => void save({ masking_enabled: v })}
      />
    </div>
  );
}

function AboutSection() {
  const authors = useAppStore((s) => s.authors);
  const version = useAppStore((s) => s.version);

  return (
    <div>
      <SectionTitle>О программе</SectionTitle>

      <div className="rounded-control border border-white/[0.06] bg-white/[0.02] p-3">
        <p className="text-[13px] font-semibold text-slate-100">OfficeMind</p>
        <p className="mono text-[11px] text-slate-500">версия {version}</p>
        <p className="mt-2 text-[11.5px] leading-relaxed text-slate-400">
          {authors?.tagline ?? "Сделано с ❤️ для офисной автоматизации"}
        </p>
        <div className="mt-2 flex flex-wrap gap-1.5">
          {(authors?.names ?? ["Роман Агафонов", "Колесико"]).map((n) => (
            <span
              key={n}
              className="pill bg-white/[0.05] text-slate-300 ring-1 ring-inset ring-white/10"
            >
              {n}
            </span>
          ))}
        </div>
      </div>

      <div className="mt-3 rounded-control border border-amber-500/25 bg-amber-500/[0.05] p-2.5">
        <p className="flex items-center gap-1 text-[11.5px] font-medium text-amber-200">
          <Shield size={12} /> Лицензирование
        </p>
        <p className="mt-1 text-[11px] leading-relaxed text-amber-200/80">
          Публичная версия — AGPLv3/GPLv3. Для коммерческого использования без копилефт-требований
          требуется коммерческая лицензия.
        </p>
        <a
          href={`mailto:${authors?.commercial_contact ?? "diecorporationsdie@gmail.com"}`}
          className="mt-1.5 inline-flex items-center gap-1 text-[11px] font-medium text-amber-400 hover:text-amber-300"
        >
          <ExternalLink size={10} /> Commercial license ·{" "}
          {authors?.commercial_contact ?? "diecorporationsdie@gmail.com"}
        </a>
      </div>
    </div>
  );
}
