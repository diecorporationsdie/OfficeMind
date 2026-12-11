// SPDX-License-Identifier: AGPL-3.0-or-later
// OfficeMind — dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.

import * as React from "react";
import { motion } from "framer-motion";
import { Archive, ChevronDown, Paperclip, Send, Sparkles, X } from "lucide-react";
import { api, ApiError } from "@/lib/api";
import { useAppStore } from "@/stores/app";
import type { ReplyContextInfo } from "@/lib/types";
import { CHANNEL_META } from "@/lib/types";
import { cn } from "@/lib/utils";
import { Spinner } from "@/components/ui/primitives";

/**
 * §6.2 — inline reply composer.
 *
 * Always available, with or without DeepSeek, including for historical messages.
 * The reply is routed by the backend into the very same account and channel.
 */
export function ReplyComposer({
  applicationId,
  onClose,
  onSent,
}: {
  applicationId: string;
  onClose: () => void;
  onSent: () => Promise<void> | void;
}) {
  const aiEnabled = useAppStore((s) => s.aiEnabled);
  const pushToast = useAppStore((s) => s.pushToast);
  const settings = useAppStore((s) => s.settings);

  const [context, setContext] = React.useState<ReplyContextInfo | null>(null);
  const [contextError, setContextError] = React.useState<string | null>(null);
  const [text, setText] = React.useState("");
  const [busy, setBusy] = React.useState(false);
  const [sending, setSending] = React.useState(false);
  const [error, setError] = React.useState<string | null>(null);
  const [channelMenu, setChannelMenu] = React.useState(false);
  const [draftSaved, setDraftSaved] = React.useState(false);
  const [overrideChannel, setOverrideChannel] = React.useState<string | null>(null);

  const textareaRef = React.useRef<HTMLTextAreaElement>(null);
  const saveTimer = React.useRef<number | undefined>(undefined);

  // Load the routing context (composer header data, §6.2).
  React.useEffect(() => {
    let cancelled = false;
    setBusy(true);
    setContextError(null);
    api
      .replyContext(applicationId)
      .then(async (ctx) => {
        if (cancelled) return;
        setContext(ctx);
        // Restore the draft (§6.3). The client id comes from the store — an
        // application id is not a client id.
        const clientId = useAppStore.getState().selectedClientId;
        if (!clientId) return;
        try {
          const detail = await api.getClient(clientId);
          const draft = detail.drafts.find((d) => d.application_id === ctx.application_id);
          if (draft && !cancelled) setText(draft.body);
        } catch {
          /* no draft */
        }
      })
      .catch((e) => {
        if (!cancelled) {
          setContextError(e instanceof Error ? e.message : String(e));
        }
      })
      .finally(() => !cancelled && setBusy(false));
    return () => {
      cancelled = true;
    };
  }, [applicationId]);

  // Autosize textarea up to ~8 rows.
  React.useEffect(() => {
    const el = textareaRef.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = `${Math.min(el.scrollHeight, 168)}px`;
  }, [text]);

  // Autosave drafts (debounced).
  React.useEffect(() => {
    if (!context || !settings?.autosave_drafts) return;
    if (saveTimer.current) window.clearTimeout(saveTimer.current);
    saveTimer.current = window.setTimeout(() => {
      if (!text.trim()) return;
      void api
        .saveDraft({
          application_id: context.application_id,
          channel_type: context.channel_type,
          account_ref: context.account_ref,
          body: text,
        })
        .then(() => {
          setDraftSaved(true);
          window.setTimeout(() => setDraftSaved(false), 1600);
        })
        .catch(() => undefined);
    }, 700);
    return () => {
      if (saveTimer.current) window.clearTimeout(saveTimer.current);
    };
  }, [text, context, settings?.autosave_drafts]);

  const send = React.useCallback(async () => {
    if (!context || !text.trim() || sending) return;
    setSending(true);
    setError(null);
    try {
      const outcome = await api.sendReply({
        application_id: context.application_id,
        body: text.trim(),
        override_channel: overrideChannel ?? undefined,
      });
      if (outcome.status === "sent") {
        // Clear the stored draft — it is no longer needed.
        void api
          .deleteDraft({
            application_id: context.application_id,
            channel_type: context.channel_type,
            account_ref: context.account_ref,
            body: "",
          })
          .catch(() => undefined);
        setText("");
        await onSent();
        onClose();
      } else {
        setError(outcome.error ?? "Не удалось отправить сообщение");
      }
    } catch (e) {
      if (e instanceof ApiError) {
        setError(e.message);
      } else {
        setError(e instanceof Error ? e.message : String(e));
      }
    } finally {
      setSending(false);
    }
  }, [context, text, sending, overrideChannel, onSent, onClose]);

  // Ctrl+Enter sends, Esc closes (§6.2).
  const onKeyDown = (e: React.KeyboardEvent<HTMLTextAreaElement>) => {
    if ((e.ctrlKey || e.metaKey) && e.key === "Enter") {
      e.preventDefault();
      void send();
    }
    if (e.key === "Escape") {
      e.preventDefault();
      if (text.trim()) {
        pushToast({
          kind: "info",
          title: "Черновик сохранён",
          detail: "Закройте композер — текст останется в черновике",
        });
      }
      onClose();
    }
  };

  const suggest = async () => {
    if (!context) return;
    setBusy(true);
    try {
      const res = await api.suggestReply(context.application_id);
      setText(res.draft);
    } catch (e) {
      pushToast({
        kind: "error",
        title: "Не удалось получить черновик",
        detail: e instanceof Error ? e.message : String(e),
      });
    } finally {
      setBusy(false);
    }
  };

  const meta = context ? CHANNEL_META[context.channel_type] : null;
  const canSend = Boolean(text.trim()) && !sending && Boolean(context?.channel_active);
  const channelUnavailable =
    context && (!context.channel_active || !context.channel_online);

  return (
    <motion.div
      initial={{ height: 0, opacity: 0 }}
      animate={{ height: "auto", opacity: 1 }}
      exit={{ height: 0, opacity: 0 }}
      transition={{ type: "spring", stiffness: 420, damping: 36 }}
      className="overflow-hidden border-t border-white/[0.08] bg-graphite-900/60"
    >
      <div className="p-2.5">
        {/* Header: where the reply goes and through which account (§6.2) */}
        <div className="mb-1.5 flex items-center gap-1.5">
          {busy && !context ? (
            <span className="text-[11px] text-slate-500">Определяю канал…</span>
          ) : context ? (
            <>
              <span className="text-[12px]">{meta?.icon ?? "💬"}</span>
              <span className="text-[11.5px] text-slate-400">Ответ в</span>
              <span className="text-[11.5px] font-medium text-slate-200">
                {context.channel_label}
              </span>
              <span className="text-[11.5px] text-slate-400">·</span>
              <span className="mono max-w-[180px] truncate text-[11px] text-neon-400">
                {context.recipient}
              </span>
              <span className="text-[11.5px] text-slate-400">·</span>
              <span className="max-w-[150px] truncate text-[11px] text-slate-500">
                {context.account_label || context.account_ref.split(/[\\/]/).pop()}
              </span>

              {context.is_historical ? (
                <span className="pill-archive ml-0.5">
                  <Archive size={9} /> архив
                </span>
              ) : null}

              {/* §5.6 — explicit channel switch for merged clients */}
              {context.options.length > 1 ? (
                <div className="relative ml-0.5">
                  <button
                    type="button"
                    onClick={() => setChannelMenu((v) => !v)}
                    className="flex items-center gap-0.5 rounded border border-white/10 px-1.5 py-[1px] text-[10.5px] text-slate-400 hover:bg-white/[0.06]"
                  >
                    канал <ChevronDown size={9} />
                  </button>
                  {channelMenu ? (
                    <div className="glass absolute left-0 top-6 z-30 w-56 rounded-control p-1">
                      {context.options.map((opt) => (
                        <button
                          key={opt.application_id}
                          type="button"
                          onClick={() => {
                            setOverrideChannel(
                              opt.channel_type === context.channel_type
                                ? null
                                : opt.channel_type,
                            );
                            setChannelMenu(false);
                          }}
                          className={cn(
                            "block w-full rounded px-2 py-1.5 text-left text-[11px]",
                            (overrideChannel ?? context.channel_type) === opt.channel_type
                              ? "bg-amber-500/15 text-amber-200"
                              : "text-slate-300 hover:bg-white/[0.06]",
                          )}
                        >
                          {CHANNEL_META[opt.channel_type]?.icon} {opt.channel_label}
                          <span className="mono ml-1 text-[10px] text-slate-500">
                            {opt.recipient}
                          </span>
                          {opt.is_historical ? " 📦" : ""}
                        </button>
                      ))}
                    </div>
                  ) : null}
                </div>
              ) : null}
            </>
          ) : (
            <span className="text-[11px] text-danger-400">Не удалось определить канал</span>
          )}

          <button
            type="button"
            onClick={onClose}
            className="btn-ghost ml-auto h-5 w-5 p-0"
            aria-label="Закрыть композер"
          >
            <X size={12} />
          </button>
        </div>

        {contextError ? (
          <p className="mb-1.5 rounded border border-danger-500/40 bg-danger-500/10 px-2 py-1 text-[11px] text-danger-400">
            {contextError}
          </p>
        ) : null}

        {channelUnavailable ? (
          <p className="mb-1.5 flex items-center gap-1.5 rounded border border-danger-500/40 bg-danger-500/10 px-2 py-1 text-[11px] text-danger-400">
            Канал недоступен — проверьте подключение аккаунта.
          </p>
        ) : null}

        <textarea
          ref={textareaRef}
          value={text}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={onKeyDown}
          placeholder="Текст ответа… Ctrl+Enter — отправить, Esc — закрыть"
          rows={2}
          className="field max-h-[168px] min-h-[52px] resize-none py-1.5 text-[12.5px] leading-relaxed"
          disabled={sending || !context}
        />

        {error ? (
          <p className="mt-1.5 flex items-start gap-1.5 rounded border border-danger-500/40 bg-danger-500/10 px-2 py-1 text-[11px] leading-snug text-danger-400">
            <span aria-hidden="true">⚠️</span>
            <span className="min-w-0 flex-1">{error}</span>
            <button
              type="button"
              onClick={() => void send()}
              className="shrink-0 font-medium text-amber-400 hover:text-amber-300"
            >
              Повторить
            </button>
          </p>
        ) : null}

        <div className="mt-1.5 flex items-center gap-1.5">
          <button
            type="button"
            className="btn-ghost h-6 gap-1 px-1.5 text-[11px] text-slate-400"
            title="Вложение"
            onClick={() =>
              pushToast({
                kind: "info",
                title: "Вложения",
                detail: "Прикрепите файл в клиенте канала — вложение уйдёт вместе с ответом",
              })
            }
          >
            <Paperclip size={12} />
          </button>

          {aiEnabled ? (
            <button
              type="button"
              onClick={() => void suggest()}
              disabled={busy}
              className="btn-ghost h-6 gap-1 px-1.5 text-[11px] text-amber-400/90 hover:text-amber-300"
              title="AI сгенерирует черновик — вы сами редактируете и отправляете"
            >
              {busy ? <Spinner /> : <Sparkles size={12} />}
              Предложить ответ
            </button>
          ) : null}

          {draftSaved ? (
            <span className="mono text-[10px] text-slate-500">📝 черновик сохранён</span>
          ) : null}

          <span className="mono ml-auto text-[10px] text-slate-600">
            {text.length > 0 ? `${text.length} симв.` : "Ctrl+Enter"}
          </span>

          <motion.button
            type="button"
            onClick={() => void send()}
            disabled={!canSend}
            whileTap={canSend ? { scale: 0.96 } : undefined}
            className={cn(
              "btn-accent h-6 gap-1 px-2.5 text-[11.5px]",
              !canSend && "opacity-45",
            )}
          >
            {sending ? <Spinner /> : <Send size={11} />}
            {sending ? "Отправляю…" : "Отправить ▸"}
          </motion.button>
        </div>

        {!aiEnabled ? (
          <p className="mt-1 text-[10px] text-slate-600">
            Ручной ответ — уйдёт в тот же аккаунт и канал.
          </p>
        ) : null}
      </div>
    </motion.div>
  );
}
