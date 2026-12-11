// SPDX-License-Identifier: AGPL-3.0-or-later
// OfficeMind — dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.

/** Domain types mirrored from the Rust DTOs (src-tauri/src/api/dto.rs). */

export type ChannelType = "telegram" | "gmailcom" | "mailru" | "whatsapp" | "max";

export type SourceKind = "new" | "historical";

export type ClientStatus = "new" | "in_progress" | "answered" | "archive";

export type Priority = "low" | "normal" | "high";

export type ClientFilter =
  | "all_new"
  | "all"
  | "new"
  | "in_progress"
  | "merged"
  | "hot"
  | "archive";

export type ClientSort = "activity" | "count" | "alpha";

export interface Client {
  id: string;
  name: string;
  phone: string | null;
  phone_masked: string | null;
  email: string | null;
  email_masked: string | null;
  company: string | null;
  city: string | null;
  tags: string[];
  is_merged: boolean;
  merged_from: string[];
  merged_channels: string[];
  merge_group_id: string | null;
  priority: Priority;
  status: ClientStatus;
  source: string | null;
  responsible: string | null;
  created_at: string;
  updated_at: string;
  last_activity: string;
  app_count: number;
  new_count: number;
  unseen_count: number;
  channel_types: ChannelType[];
  is_archive_only: boolean;
}

export interface MessageOut {
  id: string;
  body: string;
  status: "queued" | "sent" | "failed";
  error: string | null;
  channel_type: ChannelType;
  account_ref: string;
  sent_at: string | null;
  created_at: string;
  external_id: string | null;
}

export interface Application {
  id: string;
  client_id: string;
  channel_id: string;
  channel_type: ChannelType;
  channel_label: string;
  account_ref: string;
  account_label: string;
  external_message_id: string | null;
  external_thread_id: string | null;
  raw_text: string;
  summary: string | null;
  category: string | null;
  urgency: Priority | null;
  status: ClientStatus;
  ai_confidence: number | null;
  is_part_of_merge: boolean;
  merge_group_id: string | null;
  is_historical: boolean;
  is_new: boolean;
  is_unseen: boolean;
  source_kind: SourceKind;
  sender_name: string | null;
  sender_handle: string | null;
  recipient: string;
  is_manual: boolean;
  created_at: string;
  updated_at: string;
  outgoing: MessageOut[];
  has_draft: boolean;
}

export interface Channel {
  id: string;
  channel_type: ChannelType;
  label: string;
  account_ref: string;
  display_name: string;
  handle: string | null;
  icon: string;
  is_active: boolean;
  online: boolean;
  last_error: string | null;
  new_count: number;
  archive_count: number;
  unseen_count: number;
  has_credentials: boolean;
  baseline_ts: string | null;
  first_sync_done: boolean;
  archive_depth_days: number;
  last_scan_at: string | null;
}

export interface SyncState {
  channel_id: string;
  channel_type: string;
  display_name: string;
  baseline_ts: string | null;
  first_sync_done: boolean;
  archive_depth_days: number;
  last_scan_at: string | null;
  last_seen_ts: string | null;
  new_count: number;
  archive_count: number;
}

export interface GlobalStats {
  clients: number;
  applications: number;
  new_count: number;
  archive_count: number;
  unseen_count: number;
  merged_clients: number;
  drafts: number;
  channels: number;
}

export interface AiSettings {
  model: "deepseek-chat" | "deepseek-reasoner";
  temperature: number;
  max_tokens: number;
  timeout_secs: number;
  auto_merge_threshold: number;
  soft_merge_threshold: number;
  base_url: string;
}

export interface AppSettings {
  ai: AiSettings;
  auto_merge: boolean;
  auto_reply: boolean;
  auto_reply_channels: string[];
  quiet_hours: [string, string] | null;
  archive_depth_days: number;
  auto_mark_answered: boolean;
  autosave_drafts: boolean;
  poll_interval_secs: number;
  theme: string;
  density: string;
  locale: string;
  masking_enabled: boolean;
}

export interface Authors {
  names: string[];
  tagline: string;
  license: string;
  commercial_contact: string;
}

export interface Bootstrap {
  version: string;
  api_base: string;
  token: string;
  accounts_dir: string;
  db_path: string;
  ai_enabled: boolean;
  ai_key_masked: string | null;
  settings: AppSettings;
  stats: GlobalStats;
  channels: Channel[];
  sync_states: SyncState[];
  authors: Authors;
  offices: OfficeSummary[];
}

export interface ClientListResponse {
  clients: Client[];
  total: number;
  limit: number;
  offset: number;
}

export interface MergeLogEntry {
  id: string;
  method: "hard_key" | "semantic" | "manual";
  score: number | null;
  reason: string | null;
  created_at: string;
  application_ids?: string[];
}

export interface Draft {
  id: string;
  application_id: string;
  channel_type: ChannelType;
  account_ref: string;
  body: string;
  updated_at: string;
}

export interface ClientDetail {
  client: Client;
  applications: Application[];
  merge_log: MergeLogEntry[];
  drafts: Draft[];
}

export interface ReplyContextOption {
  application_id: string;
  channel_type: ChannelType;
  channel_label: string;
  account_ref: string;
  account_label: string;
  recipient: string;
  is_historical: boolean;
}

export interface ReplyContextInfo {
  application_id: string;
  channel_type: ChannelType;
  channel_label: string;
  channel_icon: string;
  account_ref: string;
  account_label: string;
  recipient: string;
  external_thread_id: string;
  reply_to_external_id: string;
  is_historical: boolean;
  channel_online: boolean;
  channel_active: boolean;
  options: ReplyContextOption[];
}

export interface SendOutcome {
  message_id: string;
  status: "sent" | "failed";
  external_id: string | null;
  channel: ChannelType;
  recipient: string;
  account_ref: string;
  is_historical: boolean;
  error: string | null;
  sent_at: string | null;
}

export interface InboxItem {
  id: string;
  channel_id: string;
  channel_type: ChannelType;
  sender_name: string | null;
  sender_handle: string | null;
  body: string;
  received_at: string | null;
  is_historical: boolean;
  is_new: boolean;
}

export interface StorageInfo {
  accounts_dir: string;
  db_path: string;
  db_size: number;
  accounts_size: number;
}

export interface AiLogEntry {
  id: string;
  stage: string;
  created_at: string;
  ok: boolean;
  error: string | null;
  request: unknown;
  response: unknown;
}

/** Realtime events pushed over the WebSocket (src-tauri/src/events.rs). */export type UiEvent =
  | {
      type: "new_application";
      client_id: string;
      client_name: string;
      channel: ChannelType;
      application_id: string;
      preview: string;
    }
  | { type: "historical_ingested"; channel: ChannelType; count: number }
  | {
      type: "merged";
      client_id: string;
      client_name: string;
      channels: ChannelType[];
      count: number;
    }
  | {
      type: "outbound_sent";
      message_id: string;
      application_id: string | null;
      channel: ChannelType;
      recipient: string;
      external_id: string;
    }
  | {
      type: "outbound_failed";
      message_id: string;
      application_id: string | null;
      channel: ChannelType;
      error: string;
    }
  | {
      type: "sync_finished";
      channel_id: string;
      new_count: number;
      archive_count: number;
      duplicates: number;
    }
  | { type: "channel_status"; channel_id: string; online: boolean; error: string | null }
  | { type: "mode_changed"; ai_enabled: boolean }
  | { type: "hello"; ai_enabled: boolean; version: string };

export const CHANNEL_META: Record<
  ChannelType,
  { label: string; icon: string; accent: string; dir: string }
> = {
  telegram: { label: "Telegram", icon: "📨", accent: "#4C8DFF", dir: "telegram" },
  gmailcom: { label: "Gmail.com", icon: "✉️", accent: "#EA4335", dir: "gmailcom" },
  mailru: { label: "Mail.ru", icon: "📬", accent: "#005FF9", dir: "mailru" },
  whatsapp: { label: "WhatsApp", icon: "💬", accent: "#25D366", dir: "whatsapp" },
  max: { label: "MAX", icon: "🟣", accent: "#8B5CF6", dir: "max" },
};

export const CHANNEL_ORDER: ChannelType[] = [
  "telegram",
  "gmailcom",
  "mailru",
  "whatsapp",
  "max",
];

export const STATUS_LABELS: Record<ClientStatus, string> = {
  new: "Новая",
  in_progress: "В работе",
  answered: "Отвечено",
  archive: "Архив",
};

export const PRIORITY_LABELS: Record<Priority, string> = {
  low: "Низкий",
  normal: "Обычный",
  high: "Высокий",
};

// ---------------------------------------------------------------------------
// Office → Director → Desk architecture
// ---------------------------------------------------------------------------

export type OfficeStatus = "idle" | "working" | "paused";
export type DeskStatus = "idle" | "working" | "paused" | "error";
export type MergeStrategy = "hard_keys_only" | "hard_keys_then_semantic" | "never";
export type InputKind = "message" | "email" | "chat" | "call" | "form" | "document";

export interface OfficeStats {
  desks: number;
  active_desks: number;
  clients: number;
  applications: number;
  new_count: number;
  archive_count: number;
  merged_clients: number;
  queue_depth: number;
}

export interface Director {
  id: string;
  office_id: string;
  name: string;
  merge_strategy: MergeStrategy;
  dedupe_enabled: boolean;
  crm_autocreate: boolean;
  instructions: string | null;
  last_report_at: string | null;
  strategy_label: string;
}

export interface Desk {
  id: string;
  office_id: string;
  channel_id: string | null;
  channel_type: ChannelType | null;
  channel_label: string | null;
  account_name: string | null;
  name: string;
  task: string | null;
  input_kinds: InputKind[];
  input_labels: string[];
  output_schema: Record<string, unknown>;
  status: DeskStatus;
  last_error: string | null;
  last_run_at: string | null;
  processed_count: number;
  queue_depth: number;
  created_at: string;
}

export interface Office {
  id: string;
  name: string;
  description: string | null;
  color: string;
  status: OfficeStatus;
  auto_merge: boolean;
  created_at: string;
  updated_at: string;
  stats: OfficeStats;
  desks: Desk[];
  director: Director | null;
}

export interface OfficeSummary {
  id: string;
  name: string;
  description: string | null;
  color: string;
  status: OfficeStatus;
  stats: OfficeStats;
  director_name: string;
  desk_names: string[];
}

export interface DirectorEvent {
  id: string;
  office_id: string;
  desk_id: string | null;
  application_id: string | null;
  client_id: string | null;
  action: string;
  detail: string | null;
  created_at: string;
}

export interface DirectorReport {
  office: { id: string; name: string; status: OfficeStatus };
  director: Director;
  stats: OfficeStats;
  actions: Record<string, number>;
  events: { id: string; desk_id: string | null; action: string; detail: string | null; created_at: string }[];
}

export interface OfficesOverview {
  offices: number;
  desks: number;
  working_desks: number;
  queue_depth: number;
  totals: OfficeStats;
  ai_enabled: boolean;
}

export const INPUT_KIND_META: Record<InputKind, { label: string; icon: string }> = {
  message: { label: "Сообщения", icon: "✉" },
  email: { label: "Почта", icon: "◫" },
  chat: { label: "Чаты", icon: "◍" },
  call: { label: "Звонки", icon: "☏" },
  form: { label: "Формы", icon: "▤" },
  document: { label: "Документы", icon: "▦" },
};

export const OFFICE_COLORS: Record<string, { ring: string; glow: string; text: string; dot: string }> = {
  plasma: {
    ring: "border-plasma-500/40",
    glow: "shadow-plasma-glow",
    text: "text-plasma-300",
    dot: "bg-plasma-400",
  },
  amber: {
    ring: "border-amber-500/40",
    glow: "shadow-amber-glow",
    text: "text-amber-300",
    dot: "bg-amber-400",
  },
  flux: {
    ring: "border-flux-400/40",
    glow: "shadow-flux-glow",
    text: "text-flux-300",
    dot: "bg-flux-400",
  },
  neon: {
    ring: "border-neon-500/40",
    glow: "shadow-plasma-glow",
    text: "text-neon-400",
    dot: "bg-neon-500",
  },
};

export function officeColor(name: string) {
  return OFFICE_COLORS[name] ?? OFFICE_COLORS.plasma;
}

export const OFFICE_STATUS_LABELS: Record<OfficeStatus, string> = {
  idle: "Ожидает",
  working: "Работает",
  paused: "Пауза",
};

export const DESK_STATUS_LABELS: Record<DeskStatus, string> = {
  idle: "Ожидает",
  working: "Обрабатывает",
  paused: "Пауза",
  error: "Ошибка",
};
