// SPDX-License-Identifier: AGPL-3.0-or-later
// OfficeMind — dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.

import * as React from "react";
import { cn } from "@/lib/utils";

/** Minimal button primitives matching the §9 visual language. */

type ButtonVariant = "ghost" | "accent" | "secondary" | "danger";
type ButtonSize = "sm" | "md" | "icon";

const variantClass: Record<ButtonVariant, string> = {
  ghost: "btn-ghost",
  accent: "btn-accent",
  secondary: "btn-secondary",
  danger: "btn-danger",
};

const sizeClass: Record<ButtonSize, string> = {
  sm: "px-2 py-1 text-xs",
  md: "px-3 py-1.5 text-sm",
  icon: "h-8 w-8 p-0",
};

export interface ButtonProps extends React.ButtonHTMLAttributes<HTMLButtonElement> {
  variant?: ButtonVariant;
  size?: ButtonSize;
}

export const Button = React.forwardRef<HTMLButtonElement, ButtonProps>(
  ({ className, variant = "ghost", size = "md", type = "button", ...props }, ref) => (
    <button
      ref={ref}
      type={type}
      className={cn(variantClass[variant], sizeClass[size], className)}
      {...props}
    />
  ),
);
Button.displayName = "Button";

/** A tiny label used next to counters and inside cards. */
export function Badge({
  children,
  className,
  tone = "neutral",
}: {
  children: React.ReactNode;
  className?: string;
  tone?: "neutral" | "new" | "archive" | "merged" | "success" | "danger";
}) {
  const toneClass = {
    neutral: "pill-status",
    new: "pill-new",
    archive: "pill-archive",
    merged: "pill-merged",
    success: "pill bg-success-500/15 text-success-400 ring-1 ring-inset ring-success-500/30",
    danger: "pill bg-danger-500/15 text-danger-400 ring-1 ring-inset ring-danger-500/30",
  }[tone];

  return <span className={cn(toneClass, className)}>{children}</span>;
}

/** Section heading inside the settings drawer. */
export function SectionTitle({
  children,
  hint,
}: {
  children: React.ReactNode;
  hint?: string;
}) {
  return (
    <div className="mb-3">
      <h3 className="text-sm font-semibold text-slate-100">{children}</h3>
      {hint ? <p className="mt-1 text-xs text-slate-500">{hint}</p> : null}
    </div>
  );
}

/** Toggle switch (§3 settings toggles). */
export function Switch({
  checked,
  onChange,
  disabled,
  label,
  description,
  id,
}: {
  checked: boolean;
  onChange: (next: boolean) => void;
  disabled?: boolean;
  label: string;
  description?: string;
  id?: string;
}) {
  const autoId = React.useId();
  const switchId = id ?? autoId;

  return (
    <div className="flex items-start justify-between gap-4 py-2">
      <div className="min-w-0">
        <label htmlFor={switchId} className="block cursor-pointer text-sm text-slate-200">
          {label}
        </label>
        {description ? (
          <p className="mt-0.5 text-xs leading-snug text-slate-500">{description}</p>
        ) : null}
      </div>
      <button
        id={switchId}
        type="button"
        role="switch"
        aria-checked={checked}
        aria-label={label}
        disabled={disabled}
        onClick={() => onChange(!checked)}
        className={cn(
          "relative mt-0.5 h-5 w-9 shrink-0 rounded-full transition-colors duration-200",
          "disabled:cursor-not-allowed disabled:opacity-40",
          checked ? "bg-amber-500/90 shadow-amber-glow" : "bg-white/12",
        )}
      >
        <span
          className={cn(
            "absolute top-0.5 h-4 w-4 rounded-full bg-white shadow transition-transform duration-200",
            checked ? "translate-x-[18px]" : "translate-x-0.5",
          )}
        />
      </button>
    </div>
  );
}

/** Inline spinner used by the composer and sync buttons. */
export function Spinner({ className }: { className?: string }) {
  return (
    <span
      className={cn(
        "inline-block h-3.5 w-3.5 animate-spin rounded-full border-2 border-current border-t-transparent",
        className,
      )}
      aria-hidden="true"
    />
  );
}

/** Skeleton block for loading states (§9.5). */
export function Skeleton({ className }: { className?: string }) {
  return <div className={cn("skeleton", className)} aria-hidden="true" />;
}

/** Empty state with a small inline SVG illustration (§9.5). */
export function EmptyState({
  title,
  description,
  action,
  icon = "inbox",
}: {
  title: string;
  description?: string;
  action?: React.ReactNode;
  icon?: "inbox" | "search" | "spark";
}) {
  return (
    <div className="flex flex-col items-center justify-center px-8 py-14 text-center">
      <div className="mb-4 rounded-2xl border border-white/[0.06] bg-white/[0.02] p-4">
        {icon === "search" ? <SearchArt /> : icon === "spark" ? <SparkArt /> : <InboxArt />}
      </div>
      <p className="text-sm font-medium text-slate-200">{title}</p>
      {description ? (
        <p className="mt-1.5 max-w-sm text-xs leading-relaxed text-slate-500">{description}</p>
      ) : null}
      {action ? <div className="mt-4">{action}</div> : null}
    </div>
  );
}

function InboxArt() {
  return (
    <svg width="48" height="48" viewBox="0 0 48 48" fill="none" aria-hidden="true">
      <rect x="6" y="12" width="36" height="26" rx="5" stroke="#3A4453" strokeWidth="1.5" />
      <path d="M6 17l15.5 11a4 4 0 0 0 5 0L42 17" stroke="#FFB020" strokeWidth="1.5" opacity="0.7" />
      <circle cx="36" cy="34" r="4" fill="#FFB020" opacity="0.25" />
    </svg>
  );
}

function SearchArt() {
  return (
    <svg width="48" height="48" viewBox="0 0 48 48" fill="none" aria-hidden="true">
      <circle cx="21" cy="21" r="12" stroke="#3A4453" strokeWidth="1.5" />
      <path d="M30 30l8 8" stroke="#FFB020" strokeWidth="1.5" strokeLinecap="round" opacity="0.7" />
    </svg>
  );
}

function SparkArt() {
  return (
    <svg width="48" height="48" viewBox="0 0 48 48" fill="none" aria-hidden="true">
      <path
        d="M24 8l3.4 8.6L36 20l-8.6 3.4L24 32l-3.4-8.6L12 20l8.6-3.4L24 8z"
        stroke="#FFB020"
        strokeWidth="1.5"
        strokeLinejoin="round"
        opacity="0.8"
      />
      <circle cx="36" cy="34" r="3" fill="#4C8DFF" opacity="0.5" />
    </svg>
  );
}
