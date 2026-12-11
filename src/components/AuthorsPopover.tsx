// SPDX-License-Identifier: AGPL-3.0-or-later
// OfficeMind — dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.

import { motion } from "framer-motion";
import { ExternalLink, Heart, Mail, Shield } from "lucide-react";
import { useAppStore } from "@/stores/app";

/** §3 — the «Авторы» popover. */
export function AuthorsPopover() {
  const open = useAppStore((s) => s.authorsOpen);
  const close = useAppStore((s) => s.closeAuthors);
  const authors = useAppStore((s) => s.authors);
  const version = useAppStore((s) => s.version);

  if (!open) return null;

  return (
    <div className="fixed inset-0 z-[64]" onClick={close}>
      <motion.div
        initial={{ opacity: 0, y: -8, scale: 0.98 }}
        animate={{ opacity: 1, y: 0, scale: 1 }}
        transition={{ type: "spring", stiffness: 420, damping: 32 }}
        className="glass absolute right-4 top-[56px] w-[300px] rounded-card p-3.5"
        onClick={(e) => e.stopPropagation()}
        role="dialog"
        aria-label="Авторы"
      >
        <p className="text-[11px] uppercase tracking-wider text-slate-500">Авторы</p>

        <ul className="mt-2 space-y-1.5">
          <AuthorRow
            name="Роман Агафонов"
            role="Идея, архитектура, продукт"
            initials="РА"
            tint="from-amber-400/30 to-amber-600/10 text-amber-200"
          />
          <AuthorRow
            name="Колесико"
            role="Разработка, интеграции"
            initials="К"
            tint="from-neon-500/30 to-neon-600/10 text-neon-400"
          />
        </ul>

        <p className="mt-3 flex items-center gap-1 text-[11.5px] text-slate-400">
          Сделано с <Heart size={11} className="text-amber-400" fill="currentColor" /> для офисной
          автоматизации
        </p>

        <div className="divider my-2.5" />

        <p className="flex items-center gap-1 text-[10.5px] text-slate-500">
          <Shield size={10} /> OfficeMind v{version} · AGPLv3/GPLv3 или коммерческая лицензия
        </p>
        <a
          href={`mailto:${authors?.commercial_contact ?? "diecorporationsdie@gmail.com"}`}
          className="mt-1 inline-flex items-center gap-1 text-[10.5px] text-amber-400 hover:text-amber-300"
        >
          <Mail size={10} /> {authors?.commercial_contact ?? "diecorporationsdie@gmail.com"}
          <ExternalLink size={9} />
        </a>
      </motion.div>
    </div>
  );
}

function AuthorRow({
  name,
  role,
  initials,
  tint,
}: {
  name: string;
  role: string;
  initials: string;
  tint: string;
}) {
  return (
    <li className="flex items-center gap-2">
      <span
        className={`grid h-7 w-7 shrink-0 place-items-center rounded-full bg-gradient-to-br text-[10px] font-semibold ${tint}`}
      >
        {initials}
      </span>
      <span className="min-w-0">
        <span className="block truncate text-[12.5px] font-medium text-slate-100">{name}</span>
        <span className="block truncate text-[10.5px] text-slate-500">{role}</span>
      </span>
    </li>
  );
}
