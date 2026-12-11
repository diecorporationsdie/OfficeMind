// SPDX-License-Identifier: AGPL-3.0-or-later
// OfficeMind — dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.

import * as React from "react";
import { Plus } from "lucide-react";
import { api } from "@/lib/api";
import { useAppStore } from "@/stores/app";
import { CHANNEL_META } from "@/lib/types";
import { cn, formatDateTime } from "@/lib/utils";
import { EmptyState, Spinner } from "@/components/ui/primitives";

/**
 * §7.2 — manual-mode inbox: messages that the heuristics did not turn into a
 * CRM record. One click turns any of them into an application.
 */
export function InboxPanel({ onClose }: { onClose: () => void }) {
  const inbox = useAppStore((s) => s.inbox);
  const refreshInbox = useAppStore((s) => s.refreshInbox);
  const loadClients = useAppStore((s) => s.loadClients);
  const pushToast = useAppStore((s) => s.pushToast);
  const [busy, setBusy] = React.useState<string | null>(null);

  React.useEffect(() => {
    void refreshInbox();
  }, [refreshInbox]);

  const promote = async (id: string) => {
    setBusy(id);
    try {
      await api.promoteInbox(id);
      await Promise.all([refreshInbox(), loadClients({ reset: true })]);
      pushToast({ kind: "info", title: "Заявка создана из сообщения" });
    } catch (e) {
      pushToast({
        kind: "error",
        title: "Не удалось создать заявку",
        detail: e instanceof Error ? e.message : String(e),
      });
    } finally {
      setBusy(null);
    }
  };

  return (
    <div className="fixed inset-0 z-[62] flex items-center justify-center">
      <div className="absolute inset-0 bg-black/55" onClick={onClose} />
      <div className="glass relative z-10 flex max-h-[80vh] w-[560px] flex-col rounded-card">
        <div className="flex items-center justify-between border-b border-white/[0.06] px-4 py-2.5">
          <div>
            <h2 className="text-sm font-semibold text-slate-100">Инбокс</h2>
            <p className="text-[11px] text-slate-500">
              Сообщения без CRM-записи — превратите в заявку одним кликом
            </p>
          </div>
          <button type="button" onClick={onClose} className="btn-ghost h-6 w-6 p-0" aria-label="Закрыть">
            ✕
          </button>
        </div>

        <div className="min-h-0 flex-1 overflow-y-auto p-3">
          {inbox.length === 0 ? (
            <EmptyState
              title="Инбокс пуст"
              description="Все входящие уже разобраны или превращены в заявки."
            />
          ) : (
            <div className="space-y-1.5">
              {inbox.map((item) => (
                <div
                  key={item.id}
                  className={cn(
                    "rounded-control border border-white/[0.06] bg-white/[0.02] px-2.5 py-2",
                    item.is_historical && "opacity-70",
                  )}
                >
                  <div className="flex items-center gap-1.5">
                    <span className="text-[11px]">
                      {CHANNEL_META[item.channel_type]?.icon ?? "•"}
                    </span>
                    <span className="text-[11.5px] text-slate-300">
                      {item.sender_name ?? item.sender_handle ?? "—"}
                    </span>
                    {item.is_historical ? (
                      <span className="pill-archive ml-auto">📦</span>
                    ) : (
                      <span className="pill-new ml-auto">🆕</span>
                    )}
                    <span className="mono text-[10px] text-slate-500">
                      {formatDateTime(item.received_at)}
                    </span>
                  </div>
                  <p className="mt-1 line-clamp-3 whitespace-pre-wrap break-words text-[12px] leading-snug text-slate-400">
                    {item.body}
                  </p>
                  <button
                    type="button"
                    onClick={() => void promote(item.id)}
                    disabled={busy === item.id}
                    className="btn-secondary mt-1.5 h-6 gap-1 px-2 text-[10.5px]"
                  >
                    {busy === item.id ? <Spinner /> : <Plus size={10} />}
                    Создать заявку из сообщения
                  </button>
                </div>
              ))}
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
