// SPDX-License-Identifier: AGPL-3.0-or-later
// OfficeMind — dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.

import * as React from "react";
import { AnimatePresence, motion } from "framer-motion";
import {
  Check,
  ChevronDown,
  Download,
  FolderOpen,
  MoreHorizontal,
  Plus,
  RefreshCw,
  Trash2,
  Power,
} from "lucide-react";
import { api } from "@/lib/api";
import { useAppStore } from "@/stores/app";
import type { Channel, ChannelType } from "@/lib/types";
import { CHANNEL_META, CHANNEL_ORDER } from "@/lib/types";
import { cn, formatTime, plural } from "@/lib/utils";
import { Spinner } from "@/components/ui/primitives";

/** §4.1 — the left column of collapsible channel accordions. */
export function ChannelsPanel() {
  const channels = useAppStore((s) => s.channels);
  const lastScanAt = useAppStore((s) => s.lastScanAt);
  const scanning = useAppStore((s) => s.scanning);
  const [open, setOpen] = React.useState<Record<ChannelType, boolean>>({
    telegram: true,
    gmailcom: true,
    mailru: false,
    whatsapp: false,
    max: false,
  });
  const [authFor, setAuthFor] = React.useState<ChannelType | null>(null);
  const [importFor, setImportFor] = React.useState<ChannelType | null>(null);

  const grouped = React.useMemo(() => {
    const map = new Map<ChannelType, Channel[]>();
    for (const type of CHANNEL_ORDER) map.set(type, []);
    for (const ch of channels) {
      const list = map.get(ch.channel_type);
      if (list) list.push(ch);
    }
    return map;
  }, [channels]);

  return (
    <aside className="flex h-full w-[320px] shrink-0 flex-col border-r border-white/[0.06] bg-graphite-850/50">
      <div className="flex items-center justify-between px-4 pb-2 pt-3.5">
        <h2 className="text-[13px] font-semibold uppercase tracking-wider text-slate-400">
          Каналы
        </h2>
        <span className="mono text-[11px] text-slate-500">
          {channels.length} {plural(channels.length, "аккаунт", "аккаунта", "аккаунтов")}
        </span>
      </div>

      <div className="flex-1 space-y-1.5 overflow-y-auto px-2.5 pb-3">
        {CHANNEL_ORDER.map((type) => (
          <ChannelAccordion
            key={type}
            type={type}
            accounts={grouped.get(type) ?? []}
            open={open[type]}
            onToggle={() => setOpen((s) => ({ ...s, [type]: !s[type] }))}
            onAdd={() => setAuthFor(type)}
            onImport={() => setImportFor(type)}
          />
        ))}
      </div>

      {/* §4.1 — agent status footer */}
      <div className="flex items-center gap-2 border-t border-white/[0.06] px-4 py-2.5">
        <span
          className={cn(
            "h-2 w-2 rounded-full",
            scanning ? "animate-pulse bg-amber-400" : "bg-success-400",
          )}
        />
        <span className="text-xs text-slate-400">
          {scanning ? "Агент сканирует…" : "Агент работает"}
        </span>
        <span className="mono ml-auto text-[11px] text-slate-500">
          скан {lastScanAt ? formatTime(lastScanAt) : "—"}
        </span>
      </div>

      <AuthModal type={authFor} onClose={() => setAuthFor(null)} />
      <ImportModal type={importFor} onClose={() => setImportFor(null)} />
    </aside>
  );
}

function ChannelAccordion({
  type,
  accounts,
  open,
  onToggle,
  onAdd,
  onImport,
}: {
  type: ChannelType;
  accounts: Channel[];
  open: boolean;
  onToggle: () => void;
  onAdd: () => void;
  onImport: () => void;
}) {
  const meta = CHANNEL_META[type];
  const newCount = accounts.reduce((n, a) => n + a.new_count, 0);
  const archiveCount = accounts.reduce((n, a) => n + a.archive_count, 0);

  return (
    <div className="overflow-hidden rounded-control border border-white/[0.05] bg-white/[0.015]">
      <div className="flex items-center gap-1 px-2 py-2">
        <button
          type="button"
          onClick={onToggle}
          aria-expanded={open}
          className="flex min-w-0 flex-1 items-center gap-2 rounded px-1 py-0.5 text-left"
        >
          <motion.span
            animate={{ rotate: open ? 0 : -90 }}
            transition={{ type: "spring", stiffness: 500, damping: 34 }}
            className="text-slate-500"
          >
            <ChevronDown size={14} />
          </motion.span>
          <span
            className="grid h-6 w-6 place-items-center rounded-[7px] text-[13px]"
            style={{ backgroundColor: `${meta.accent}1f` }}
            aria-hidden="true"
          >
            {meta.icon}
          </span>
          <span className="min-w-0 flex-1">
            <span className="block truncate text-[13px] font-medium text-slate-200">
              {meta.label}
            </span>
            <span className="mono block text-[10.5px] text-slate-500">
              {accounts.length} {plural(accounts.length, "аккаунт", "аккаунта", "аккаунтов")}
              {newCount > 0 ? ` · ${newCount} новых` : ""}
              {archiveCount > 0 ? ` · ${archiveCount} в архиве` : ""}
            </span>
          </span>
        </button>

        <button
          type="button"
          onClick={onAdd}
          className="btn-ghost h-6 w-6 p-0"
          title={`Добавить аккаунт ${meta.label}`}
          aria-label={`Добавить аккаунт ${meta.label}`}
        >
          <Plus size={13} />
        </button>
        <button
          type="button"
          onClick={onImport}
          className="btn-ghost h-6 w-6 p-0"
          title="Массовый импорт файлов сессий"
          aria-label={`Массовый импорт ${meta.label}`}
        >
          <Download size={13} />
        </button>
      </div>

      <AnimatePresence initial={false}>
        {open ? (
          <motion.div
            key="body"
            initial={{ height: 0, opacity: 0 }}
            animate={{ height: "auto", opacity: 1 }}
            exit={{ height: 0, opacity: 0 }}
            transition={{ type: "spring", stiffness: 420, damping: 36 }}
            className="overflow-hidden"
          >
            <div className="space-y-0.5 border-t border-white/[0.05] px-1.5 py-1.5">
              {accounts.length === 0 ? (
                <p className="px-2 py-2 text-[11.5px] leading-snug text-slate-500">
                  Нет аккаунтов. Нажмите «+», чтобы авторизовать, или «⬇» для импорта сессий.
                </p>
              ) : (
                accounts.map((account) => <AccountRow key={account.id} account={account} />)
              )}
            </div>
          </motion.div>
        ) : null}
      </AnimatePresence>
    </div>
  );
}

function AccountRow({ account }: { account: Channel }) {
  const [menuOpen, setMenuOpen] = React.useState(false);
  const [busy, setBusy] = React.useState(false);
  const pushToast = useAppStore((s) => s.pushToast);
  const refreshChannels = useAppStore((s) => s.refreshChannels);
  const syncChannel = useAppStore((s) => s.syncChannel);
  const ref = React.useRef<HTMLDivElement>(null);

  React.useEffect(() => {
    if (!menuOpen) return;
    const onDocClick = (e: MouseEvent) => {
      if (ref.current && !ref.current.contains(e.target as Node)) setMenuOpen(false);
    };
    document.addEventListener("mousedown", onDocClick);
    return () => document.removeEventListener("mousedown", onDocClick);
  }, [menuOpen]);

  const reconnect = async () => {
    setBusy(true);
    try {
      const res = await api.checkChannel(account.id);
      if (res.ok) {
        pushToast({ kind: "info", title: `${account.label}: сессия активна` });
      } else {
        pushToast({
          kind: "error",
          title: `${account.label}: переподключение не удалось`,
          detail: res.error,
        });
      }
      await refreshChannels();
    } finally {
      setBusy(false);
      setMenuOpen(false);
    }
  };

  const remove = async () => {
    setBusy(true);
    try {
      await api.deleteChannel(account.id);
      await refreshChannels();
      pushToast({ kind: "info", title: `Аккаунт ${account.display_name} удалён` });
    } catch (e) {
      pushToast({
        kind: "error",
        title: "Не удалось удалить аккаунт",
        detail: e instanceof Error ? e.message : String(e),
      });
    } finally {
      setBusy(false);
      setMenuOpen(false);
    }
  };

  const openFolder = async () => {
    try {
      const res = await api.channelFolder(account.id);
      pushToast({
        kind: "info",
        title: "Папка сессии",
        detail: res.path,
      });
    } catch {
      /* ignore */
    }
    setMenuOpen(false);
  };

  const toggleActive = async () => {
    try {
      await api.patchChannel(account.id, { is_active: !account.is_active });
      await refreshChannels();
    } catch {
      /* ignore */
    }
    setMenuOpen(false);
  };

  return (
    <div
      ref={ref}
      className="group relative flex items-center gap-2 rounded-[8px] px-2 py-1.5 transition-colors hover:bg-white/[0.035]"
    >
      <span
        className="grid h-6 w-6 shrink-0 place-items-center rounded-full bg-white/[0.06] text-[10px] font-semibold text-slate-300"
        aria-hidden="true"
      >
        {account.display_name.slice(0, 2).toUpperCase()}
      </span>

      <div className="min-w-0 flex-1">
        <p className="truncate text-[12.5px] leading-tight text-slate-200">
          {account.display_name}
        </p>
        <p className="mono truncate text-[10.5px] leading-tight text-slate-500">
          {account.handle ?? account.account_ref.split(/[\\/]/).pop()}
        </p>
      </div>

      {/* online dot */}
      <span
        className={cn(
          "h-1.5 w-1.5 shrink-0 rounded-full",
          !account.is_active
            ? "bg-slate-600"
            : account.online
              ? "bg-success-400"
              : "bg-amber-500/70",
        )}
        title={
          !account.is_active ? "Отключён" : account.online ? "В сети" : "Требует переподключения"
        }
      />

      {account.unseen_count > 0 ? (
        <span className="rounded-full bg-amber-500/20 px-1.5 py-[1px] text-[10px] font-semibold text-amber-300 ring-1 ring-inset ring-amber-500/30">
          {account.unseen_count}
        </span>
      ) : null}

      <button
        type="button"
        onClick={() => setMenuOpen((v) => !v)}
        className="btn-ghost h-6 w-6 p-0 opacity-0 group-hover:opacity-100 focus-visible:opacity-100"
        aria-label={`Действия с аккаунтом ${account.display_name}`}
      >
        {busy ? <Spinner /> : <MoreHorizontal size={13} />}
      </button>

      <AnimatePresence>
        {menuOpen ? (
          <motion.div
            initial={{ opacity: 0, y: -4, scale: 0.98 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: -4, scale: 0.98 }}
            transition={{ duration: 0.12 }}
            className="glass absolute right-1 top-8 z-30 w-52 overflow-hidden rounded-control p-1"
            role="menu"
          >
            <MenuItem icon={<RefreshCw size={13} />} onClick={() => void reconnect()}>
              Переподключить
            </MenuItem>
            <MenuItem icon={<RefreshCw size={13} />} onClick={() => void syncChannel(account.id)}>
              Синхронизировать сейчас
            </MenuItem>
            <MenuItem icon={<FolderOpen size={13} />} onClick={() => void openFolder()}>
              Открыть папку сессии
            </MenuItem>
            <MenuItem
              icon={account.is_active ? <Power size={13} /> : <Check size={13} />}
              onClick={() => void toggleActive()}
            >
              {account.is_active ? "Отключить аккаунт" : "Включить аккаунт"}
            </MenuItem>
            <div className="my-1 h-px bg-white/[0.06]" />
            <MenuItem icon={<Trash2 size={13} />} danger onClick={() => void remove()}>
              Удалить
            </MenuItem>
          </motion.div>
        ) : null}
      </AnimatePresence>
    </div>
  );
}

function MenuItem({
  icon,
  children,
  onClick,
  danger,
}: {
  icon: React.ReactNode;
  children: React.ReactNode;
  onClick: () => void;
  danger?: boolean;
}) {
  return (
    <button
      type="button"
      role="menuitem"
      onClick={onClick}
      className={cn(
        "flex w-full items-center gap-2 rounded px-2 py-1.5 text-left text-xs transition-colors",
        danger
          ? "text-danger-400 hover:bg-danger-500/10"
          : "text-slate-300 hover:bg-white/[0.06] hover:text-white",
      )}
    >
      {icon}
      {children}
    </button>
  );
}

/** Modal for authorizing a single account of one provider (§2.3 «+»). */
function AuthModal({ type, onClose }: { type: ChannelType | null; onClose: () => void }) {
  const refreshChannels = useAppStore((s) => s.refreshChannels);
  const pushToast = useAppStore((s) => s.pushToast);
  const accountsDir = useAppStore((s) => s.accountsDir);
  const [displayName, setDisplayName] = React.useState("");
  const [handle, setHandle] = React.useState("");
  const [login, setLogin] = React.useState("");
  const [password, setPassword] = React.useState("");
  const [token, setToken] = React.useState("");
  const [apiId, setApiId] = React.useState("");
  const [apiHash, setApiHash] = React.useState("");
  const [phone, setPhone] = React.useState("");
  const [busy, setBusy] = React.useState(false);
  const [error, setError] = React.useState<string | null>(null);

  React.useEffect(() => {
    if (!type) return;
    setDisplayName("");
    setHandle("");
    setLogin("");
    setPassword("");
    setToken("");
    setApiId("");
    setApiHash("");
    setPhone("");
    setError(null);
  }, [type]);

  if (!type) return null;
  const meta = CHANNEL_META[type];

  const submit = async () => {
    if (!displayName.trim()) {
      setError("Укажите название аккаунта");
      return;
    }
    setBusy(true);
    setError(null);
    try {
      await api.createChannel({
        channel_type: type,
        display_name: displayName.trim(),
        handle: handle.trim() || undefined,
        login: login.trim() || undefined,
        password: password || undefined,
        token: token.trim() || undefined,
        api_id: apiId.trim() || undefined,
        api_hash: apiHash.trim() || undefined,
        phone: phone.trim() || undefined,
      });
      await refreshChannels();
      pushToast({
        kind: "info",
        title: `${meta.label}: аккаунт добавлен`,
        detail: "Точка старта зафиксирована — старые сообщения станут архивом",
      });
      onClose();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <ModalShell title={`${meta.icon} Авторизация ${meta.label}`} onClose={onClose}>
      <p className="mb-3 rounded-control border border-amber-500/20 bg-amber-500/[0.06] px-2.5 py-2 text-[11.5px] leading-snug text-amber-200/90">
        Секреты сохраняются в Windows Credential Manager. В{" "}
        <span className="mono">accounts/{meta.dir}/</span> пишется только метаданные и ссылка на
        ключ.
      </p>

      <Field label="Название аккаунта" value={displayName} onChange={setDisplayName} placeholder="Рабочий" autoFocus />

      {type === "telegram" ? (
        <>
          <Field label="Телефон" value={phone} onChange={setPhone} placeholder="+7 999 123-45-67" />
          <Field label="API ID" value={apiId} onChange={setApiId} placeholder="1234567" />
          <Field label="API HASH" value={apiHash} onChange={setApiHash} placeholder="abcdef0123456789" />
        </>
      ) : null}

      {type === "gmailcom" || type === "mailru" ? (
        <>
          <Field label="Логин (e-mail)" value={login} onChange={setLogin} placeholder="name@example.com" />
          <Field
            label="Пароль приложения"
            value={password}
            onChange={setPassword}
            type="password"
            placeholder="•••• •••• •••• ••••"
          />
        </>
      ) : null}

      {type === "whatsapp" ? (
        <Field label="Номер телефона" value={phone} onChange={setPhone} placeholder="+7 999 123-45-67" />
      ) : null}

      {type === "max" ? (
        <Field label="Токен бота" value={token} onChange={setToken} type="password" placeholder="токен из MAX" />
      ) : null}

      <Field
        label="Handle (необязательно)"
        value={handle}
        onChange={setHandle}
        placeholder={type === "telegram" ? "@username" : "для отображения"}
      />

      <p className="mono mt-2 break-all text-[10.5px] text-slate-500">
        Папка: {accountsDir}\{meta.dir}
      </p>

      {error ? (
        <p className="mt-2 rounded border border-danger-500/40 bg-danger-500/10 px-2 py-1.5 text-[11.5px] text-danger-400">
          {error}
        </p>
      ) : null}

      <div className="mt-4 flex justify-end gap-2">
        <button type="button" className="btn-secondary" onClick={onClose}>
          Отмена
        </button>
        <button type="button" className="btn-accent" onClick={() => void submit()} disabled={busy}>
          {busy ? <Spinner /> : null}
          {busy ? "Сохраняю…" : "Добавить аккаунт"}
        </button>
      </div>
    </ModalShell>
  );
}

/** Mass session-file import (§2.3 «⬇», §4.1). */
function ImportModal({ type, onClose }: { type: ChannelType | null; onClose: () => void }) {
  const refreshChannels = useAppStore((s) => s.refreshChannels);
  const pushToast = useAppStore((s) => s.pushToast);
  const channels = useAppStore((s) => s.channels);
  const [files, setFiles] = React.useState<string[]>([]);
  const [busy, setBusy] = React.useState(false);
  const [progress, setProgress] = React.useState<{ file: string; ok: boolean; error?: string }[]>([]);

  React.useEffect(() => {
    setFiles([]);
    setProgress([]);
  }, [type]);

  if (!type) return null;
  const meta = CHANNEL_META[type];
  const accounts = channels.filter((c) => c.channel_type === type);

  const onPick = (e: React.ChangeEvent<HTMLInputElement>) => {
    const picked = Array.from(e.target.files ?? []).map((f) => f.name);
    setFiles((prev) => Array.from(new Set([...prev, ...picked])));
  };

  const run = async () => {
    const target = accounts[0];
    if (!target) {
      pushToast({
        kind: "error",
        title: "Сначала добавьте хотя бы один аккаунт",
        detail: "Импорт привязывается к существующему аккаунту канала",
      });
      return;
    }
    setBusy(true);
    try {
      const res = await api.importChannelFiles(target.id, files);
      setProgress(res.imported);
      await refreshChannels();
      pushToast({
        kind: "info",
        title: `Импорт ${meta.label}`,
        detail: `Файлов обработано: ${res.imported.length}`,
      });
    } catch (e) {
      pushToast({
        kind: "error",
        title: "Импорт не удался",
        detail: e instanceof Error ? e.message : String(e),
      });
    } finally {
      setBusy(false);
    }
  };

  return (
    <ModalShell title={`${meta.icon} Массовый импорт · ${meta.label}`} onClose={onClose}>
      <p className="mb-3 text-[11.5px] leading-snug text-slate-400">
        Перетащите файлы сессий в папку{" "}
        <span className="mono text-slate-300">accounts/{meta.dir}/</span> и выберите их здесь.
        Импорт перефиксирует точку старта — всё загруженное станет архивом.
      </p>

      <label
        className="flex cursor-pointer flex-col items-center justify-center gap-2 rounded-control border border-dashed border-white/15 bg-white/[0.02] px-4 py-8 text-center transition-colors hover:border-amber-500/40 hover:bg-amber-500/[0.04]"
        onDragOver={(e) => e.preventDefault()}
        onDrop={(e) => {
          e.preventDefault();
          const dropped = Array.from(e.dataTransfer.files).map((f) => f.name);
          setFiles((prev) => Array.from(new Set([...prev, ...dropped])));
        }}
      >
        <Download size={20} className="text-slate-500" />
        <span className="text-xs text-slate-400">Перетащите файлы или нажмите для выбора</span>
        <input type="file" multiple className="hidden" onChange={onPick} />
      </label>

      {files.length > 0 ? (
        <ul className="mt-2 max-h-40 space-y-0.5 overflow-y-auto">
          {files.map((f) => {
            const state = progress.find((p) => p.file === f);
            return (
              <li
                key={f}
                className="mono flex items-center gap-2 rounded bg-white/[0.03] px-2 py-1 text-[11px] text-slate-300"
              >
                <span className="truncate">{f}</span>
                <span className="ml-auto shrink-0">
                  {state ? (state.ok ? "✅" : `❌ ${state.error ?? ""}`) : "•"}
                </span>
              </li>
            );
          })}
        </ul>
      ) : null}

      <div className="mt-4 flex justify-end gap-2">
        <button type="button" className="btn-secondary" onClick={onClose}>
          Закрыть
        </button>
        <button
          type="button"
          className="btn-accent"
          disabled={busy || files.length === 0}
          onClick={() => void run()}
        >
          {busy ? <Spinner /> : null}
          Импортировать ({files.length})
        </button>
      </div>
    </ModalShell>
  );
}

function Field({
  label,
  value,
  onChange,
  placeholder,
  type = "text",
  autoFocus,
}: {
  label: string;
  value: string;
  onChange: (v: string) => void;
  placeholder?: string;
  type?: string;
  autoFocus?: boolean;
}) {
  return (
    <div className="mb-2.5">
      <label className="label">{label}</label>
      <input
        className="field"
        type={type}
        value={value}
        placeholder={placeholder}
        autoFocus={autoFocus}
        onChange={(e) => onChange(e.target.value)}
      />
    </div>
  );
}

export function ModalShell({
  title,
  children,
  onClose,
  width = "w-[420px]",
}: {
  title: string;
  children: React.ReactNode;
  onClose: () => void;
  width?: string;
}) {
  React.useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [onClose]);

  return (
    <div className="fixed inset-0 z-[70] flex items-center justify-center">
      <motion.div
        initial={{ opacity: 0 }}
        animate={{ opacity: 1 }}
        exit={{ opacity: 0 }}
        className="absolute inset-0 bg-black/60 backdrop-blur-[2px]"
        onClick={onClose}
      />
      <motion.div
        initial={{ opacity: 0, y: 12, scale: 0.98 }}
        animate={{ opacity: 1, y: 0, scale: 1 }}
        transition={{ type: "spring", stiffness: 420, damping: 34 }}
        className={cn("glass relative z-10 max-h-[86vh] overflow-y-auto rounded-card p-4", width)}
        role="dialog"
        aria-modal="true"
        aria-label={title}
      >
        <div className="mb-3 flex items-center justify-between">
          <h2 className="text-sm font-semibold text-slate-100">{title}</h2>
          <button
            type="button"
            onClick={onClose}
            className="btn-ghost h-6 w-6 p-0"
            aria-label="Закрыть"
          >
            ✕
          </button>
        </div>
        {children}
      </motion.div>
    </div>
  );
}
