// SPDX-License-Identifier: AGPL-3.0-or-later
// OfficeMind — dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.

import { AnimatePresence, motion } from "framer-motion";
import { X } from "lucide-react";
import { useAppStore } from "@/stores/app";
import { cn } from "@/lib/utils";

/** Glass toast stack (§9.5). */
export function Toasts() {
  const toasts = useAppStore((s) => s.toasts);
  const dismiss = useAppStore((s) => s.dismissToast);

  return (
    <div
      className="pointer-events-none fixed bottom-5 right-5 z-[60] flex w-[360px] flex-col gap-2"
      role="status"
      aria-live="polite"
    >
      <AnimatePresence initial={false}>
        {toasts.map((toast) => {
          const accent = {
            new: "border-amber-500/35 shadow-amber-glow",
            merged: "border-amber-500/35 shadow-amber-glow",
            sent: "border-success-500/35",
            error: "border-danger-500/40",
            info: "border-white/10",
            archive: "border-white/10",
          }[toast.kind];

          const icon = {
            new: "🆕",
            merged: "🔗",
            sent: "✅",
            error: "⚠️",
            info: "ℹ️",
            archive: "📦",
          }[toast.kind];

          return (
            <motion.div
              key={toast.id}
              layout
              initial={{ opacity: 0, y: 14, scale: 0.97 }}
              animate={{ opacity: 1, y: 0, scale: 1 }}
              exit={{ opacity: 0, x: 24, scale: 0.97 }}
              transition={{ type: "spring", stiffness: 420, damping: 32 }}
              className={cn(
                "pointer-events-auto glass flex items-start gap-2.5 rounded-control px-3 py-2.5",
                accent,
              )}
            >
              <span className="mt-[1px] text-base leading-none" aria-hidden="true">
                {icon}
              </span>
              <div className="min-w-0 flex-1">
                <p className="truncate text-sm font-medium text-slate-100">{toast.title}</p>
                {toast.detail ? (
                  <p className="mt-0.5 line-clamp-2 text-xs leading-snug text-slate-400">
                    {toast.detail}
                  </p>
                ) : null}
                {toast.actionLabel ? (
                  <button
                    type="button"
                    onClick={() => {
                      toast.onAction?.();
                      dismiss(toast.id);
                    }}
                    className="mt-1.5 text-xs font-medium text-amber-400 hover:text-amber-300"
                  >
                    {toast.actionLabel} →
                  </button>
                ) : null}
              </div>
              <button
                type="button"
                aria-label="Закрыть уведомление"
                onClick={() => dismiss(toast.id)}
                className="mt-0.5 rounded p-0.5 text-slate-500 transition-colors hover:bg-white/10 hover:text-slate-200"
              >
                <X size={13} />
              </button>
            </motion.div>
          );
        })}
      </AnimatePresence>
    </div>
  );
}
