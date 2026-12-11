// SPDX-License-Identifier: AGPL-3.0-or-later
// OfficeMind — dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.

/**
 * Static demo backend.
 *
 * OfficeMind is a local desktop app: its real API only exists inside the Tauri
 * window. When the built frontend is opened as a plain web page (GitHub Pages,
 * a design review, a screenshot run) there is no backend to talk to.
 *
 * This module supplies an in-memory implementation of the same shapes, so the
 * published demo is fully explorable — offices, directors, desks, CRM, reply
 * composer — without pretending a real mailbox is connected.
 *
 * Nothing here touches the network, and it is only reachable when
 * `window.__OFFICEMIND_BOOT__` is absent AND `?demo` / the build flag is set.
 */

import type {
  AppSettings,
  Application,
  Bootstrap,
  Channel,
  Client,
  ClientDetail,
  Desk,
  Director,
  DirectorEvent,
  GlobalStats,
  InputKind,
  Office,
  OfficeSummary,
  OfficesOverview,
  SyncState,
} from "./types";

const now = () => new Date().toISOString();
const minutesAgo = (m: number) => new Date(Date.now() - m * 60_000).toISOString();
const daysAgo = (d: number) => new Date(Date.now() - d * 86_400_000).toISOString();
const uid = (() => {
  let n = 0;
  return (prefix: string) => `${prefix}-${(n += 1)}`;
})();

// ---------------------------------------------------------------------------
// Seed data
// ---------------------------------------------------------------------------

const settings: AppSettings = {
  ai: {
    model: "deepseek-chat",
    temperature: 0.2,
    max_tokens: 1024,
    timeout_secs: 45,
    auto_merge_threshold: 0.8,
    soft_merge_threshold: 0.55,
    base_url: "https://api.deepseek.com",
  },
  auto_merge: true,
  auto_reply: false,
  auto_reply_channels: [],
  quiet_hours: ["22:00", "08:00"],
  archive_depth_days: 30,
  auto_mark_answered: true,
  autosave_drafts: true,
  poll_interval_secs: 60,
  theme: "dark",
  density: "comfortable",
  locale: "ru",
  masking_enabled: true,
};

interface DemoClientSeed {
  name: string;
  phone?: string;
  email?: string;
  company?: string;
  city?: string;
  channels: ("telegram" | "mailru" | "gmailcom" | "whatsapp" | "max")[];
  status: Client["status"];
  priority: Client["priority"];
  merged?: boolean;
  tags?: string[];
  applications: {
    channel: "telegram" | "mailru" | "gmailcom" | "whatsapp" | "max";
    body: string;
    summary?: string;
    historical: boolean;
    minutesAgo: number;
    urgency?: "low" | "normal" | "high";
  }[];
}

const CLIENT_SEEDS: DemoClientSeed[] = [
  {
    name: "Анна Ковалёва",
    phone: "+7 999 123-45-67",
    email: "anna@example.com",
    company: "ИП Ковалёва",
    city: "Владивосток",
    channels: ["telegram", "mailru"],
    status: "new",
    priority: "high",
    merged: true,
    tags: ["сайт", "срочно"],
    applications: [
      {
        channel: "telegram",
        body: "Здравствуйте! Нужен сайт под ключ для студии маникюра. Сроки — до конца месяца, бюджет обсуждаем. Телефон +7 999 123-45-67.",
        summary: "Сайт под ключ для студии маникюра, срок — месяц",
        historical: false,
        minutesAgo: 12,
        urgency: "high",
      },
      {
        channel: "mailru",
        body: "Добрый день! Продублирую заявку письмом: нужен сайт для студии, желательно с онлайн-записью. Анна, +79991234567.",
        summary: "Дубль заявки на сайт с онлайн-записью",
        historical: false,
        minutesAgo: 48,
        urgency: "high",
      },
      {
        channel: "mailru",
        body: "Ранее писала про логотип — вопрос пока отложила.",
        summary: "Отложенный вопрос по логотипу",
        historical: true,
        minutesAgo: 60 * 24 * 9,
      },
    ],
  },
  {
    name: "Борис Тимофеев",
    phone: "+7 914 555-22-11",
    email: "b.timofeev@example.ru",
    company: "ООО «Дальстрой»",
    city: "Хабаровск",
    channels: ["gmailcom"],
    status: "in_progress",
    priority: "normal",
    tags: ["интеграция"],
    applications: [
      {
        channel: "gmailcom",
        body: "Коллеги, интересует интеграция вашего CRM с нашей 1С. Пришлите, пожалуйста, коммерческое предложение и сроки.",
        summary: "Запрос КП на интеграцию CRM с 1С",
        historical: false,
        minutesAgo: 95,
      },
      {
        channel: "gmailcom",
        body: "Уточнение: у нас 12 пользователей, сервер локальный.",
        summary: "Уточнение по числу пользователей",
        historical: false,
        minutesAgo: 40,
      },
    ],
  },
  {
    name: "Мария Соколова",
    email: "m.sokolova@example.com",
    channels: ["whatsapp"],
    status: "answered",
    priority: "normal",
    tags: ["поддержка"],
    applications: [
      {
        channel: "whatsapp",
        body: "Добрый день! Не приходит уведомление о новых заявках на почту. Что проверить?",
        summary: "Не приходят уведомления о заявках",
        historical: false,
        minutesAgo: 180,
      },
    ],
  },
  {
    name: "Игорь Лебедев",
    phone: "+7 902 777-88-99",
    channels: ["max"],
    status: "new",
    priority: "low",
    applications: [
      {
        channel: "max",
        body: "Подскажите, есть ли у вас тариф для небольшой команды из трёх человек?",
        summary: "Вопрос про тариф для трёх человек",
        historical: false,
        minutesAgo: 320,
      },
    ],
  },
  {
    name: "Ольга Панова",
    email: "o.panova@example.ru",
    company: "Студия «Палитра»",
    channels: ["mailru"],
    status: "archive",
    priority: "normal",
    applications: [
      {
        channel: "mailru",
        body: "Запрос прайса на рекламу в прошлом сезоне. Отвечено, клиент ушёл к конкурентам.",
        summary: "Архивный запрос прайса на рекламу",
        historical: true,
        minutesAgo: 60 * 24 * 47,
      },
      {
        channel: "mailru",
        body: "Спасибо, вопрос закрыт.",
        summary: "Закрытие обращения",
        historical: true,
        minutesAgo: 60 * 24 * 44,
      },
    ],
  },
  {
    name: "Дмитрий Ершов",
    phone: "+7 961 222-33-44",
    email: "d.ershov@example.com",
    channels: ["telegram"],
    status: "in_progress",
    priority: "high",
    merged: true,
    tags: ["аудит"],
    applications: [
      {
        channel: "telegram",
        body: "Нужен аудит текущего сайта: скорость, SEO, конверсия. Сколько будет стоить?",
        summary: "Аудит сайта: скорость, SEO, конверсия",
        historical: false,
        minutesAgo: 55,
        urgency: "high",
      },
    ],
  },
];

// ---------------------------------------------------------------------------
// Mutable in-memory store
// ---------------------------------------------------------------------------

interface Store {
  offices: Office[];
  clients: Client[];
  applications: Application[];
  details: Map<string, ClientDetail>;
  channels: Channel[];
  events: DirectorEvent[];
}

function buildChannel(
  type: "telegram" | "mailru" | "gmailcom" | "whatsapp" | "max",
  name: string,
  handle: string,
): Channel {
  const meta = {
    telegram: { label: "Telegram", icon: "📨" },
    gmailcom: { label: "Gmail.com", icon: "✉️" },
    mailru: { label: "Mail.ru", icon: "📬" },
    whatsapp: { label: "WhatsApp", icon: "💬" },
    max: { label: "MAX", icon: "🟣" },
  }[type];
  return {
    id: `ch-${type}`,
    channel_type: type,
    label: meta.label,
    account_ref: `accounts/${type}/demo.json`,
    display_name: name,
    handle,
    icon: meta.icon,
    is_active: true,
    online: true,
    last_error: null,
    new_count: 0,
    archive_count: 0,
    unseen_count: 0,
    has_credentials: true,
    baseline_ts: daysAgo(30),
    first_sync_done: true,
    archive_depth_days: 30,
    last_scan_at: minutesAgo(4),
  };
}

function makeDirector(officeId: string): Director {
  return {
    id: `dir-${officeId}`,
    office_id: officeId,
    name: "Директор",
    merge_strategy: "hard_keys_then_semantic",
    dedupe_enabled: true,
    crm_autocreate: true,
    instructions: null,
    last_report_at: minutesAgo(4),
    strategy_label: "Жёсткие ключи + семантика",
  };
}

function makeDesk(
  officeId: string,
  name: string,
  task: string,
  channelType: "telegram" | "mailru" | "gmailcom" | "whatsapp" | "max",
  kinds: InputKind[],
  status: Desk["status"],
  processed: number,
  queue: number,
): Desk {
  return {
    id: uid("desk"),
    office_id: officeId,
    channel_id: `ch-${channelType}`,
    channel_type: channelType,
    channel_label: {
      telegram: "Telegram",
      mailru: "Mail.ru",
      gmailcom: "Gmail.com",
      whatsapp: "WhatsApp",
      max: "MAX",
    }[channelType],
    account_name: "Демо-аккаунт",
    name,
    task,
    input_kinds: kinds,
    input_labels: kinds.map((k) => ({ message: "Сообщения", email: "Почта", chat: "Чаты", call: "Звонки", form: "Формы", document: "Документы" }[k])),
    output_schema: {},
    status,
    last_error: null,
    last_run_at: minutesAgo(4),
    processed_count: processed,
    queue_depth: queue,
    created_at: daysAgo(20),
  };
}

function emptyStats() {
  return {
    desks: 0,
    active_desks: 0,
    clients: 0,
    applications: 0,
    new_count: 0,
    archive_count: 0,
    merged_clients: 0,
    queue_depth: 0,
  };
}

function seed(): Store {
  const salesId = "office-sales";
  const supportId = "office-support";
  const partnersId = "office-partners";

  const offices: Office[] = [
    {
      id: salesId,
      name: "Офис продаж",
      description: "Заявки на сайты, рекламу и поддержку",
      color: "plasma",
      status: "working",
      auto_merge: true,
      created_at: daysAgo(34),
      updated_at: now(),
      stats: emptyStats(),
      desks: [
        makeDesk(salesId, "Стол входящих", "разбирать заявки на сайты и собирать контакты", "telegram", ["message", "chat"], "working", 128, 3),
        makeDesk(salesId, "Почтовый стол", "собирать счета и реквизиты из почты", "mailru", ["email", "document"], "idle", 64, 0),
      ],
      director: makeDirector(salesId),
    },
    {
      id: supportId,
      name: "Офис поддержки",
      description: "Вопросы действующих клиентов",
      color: "flux",
      status: "working",
      auto_merge: true,
      created_at: daysAgo(21),
      updated_at: now(),
      stats: emptyStats(),
      desks: [
        makeDesk(supportId, "Стол поддержки", "отвечать на вопросы и эскалировать баги", "whatsapp", ["message"], "working", 51, 1),
      ],
      director: makeDirector(supportId),
    },
    {
      id: partnersId,
      name: "Офис партнёров",
      description: "Партнёрские заявки и интеграции",
      color: "neon",
      status: "idle",
      auto_merge: true,
      created_at: daysAgo(6),
      updated_at: now(),
      stats: emptyStats(),
      desks: [],
      director: makeDirector(partnersId),
    },
  ];

  const channels: Channel[] = [
    buildChannel("telegram", "Рабочий TG", "@rom_agafonov"),
    buildChannel("gmailcom", "Почта Gmail", "sales@example.com"),
    buildChannel("mailru", "Почта Mail.ru", "sales@example.ru"),
    buildChannel("whatsapp", "WhatsApp бизнес", "+7 999 000-11-22"),
    buildChannel("max", "MAX бот", "@officemind_bot"),
  ];

  const clients: Client[] = [];
  const applications: Application[] = [];
  const details = new Map<string, ClientDetail>();
  const events: DirectorEvent[] = [];

  CLIENT_SEEDS.forEach((seedClient, index) => {
    const clientId = `client-${index + 1}`;
    const apps: Application[] = seedClient.applications.map((a, ai) => {
      const appId = `app-${index + 1}-${ai + 1}`;
      const isHistorical = a.historical;
      return {
        id: appId,
        client_id: clientId,
        channel_id: `ch-${a.channel}`,
        channel_type: a.channel,
        channel_label: { telegram: "Telegram", mailru: "Mail.ru", gmailcom: "Gmail.com", whatsapp: "WhatsApp", max: "MAX" }[a.channel],
        account_ref: `accounts/${a.channel}/demo.json`,
        account_label: "Демо-аккаунт",
        external_message_id: `demo-${appId}`,
        external_thread_id: `thread-${clientId}-${a.channel}`,
        raw_text: a.body,
        summary: a.summary ?? null,
        category: isHistorical ? "noise" : "request",
        urgency: a.urgency ?? "normal",
        status: isHistorical ? "archive" : seedClient.status === "archive" ? "archive" : "new",
        ai_confidence: isHistorical ? 0.62 : 0.91,
        is_part_of_merge: Boolean(seedClient.merged) && seedClient.applications.length > 1,
        merge_group_id: seedClient.merged ? `merge-${clientId}` : null,
        is_historical: isHistorical,
        is_new: !isHistorical,
        is_unseen: !isHistorical && ai < 2,
        source_kind: isHistorical ? "historical" : "new",
        sender_name: seedClient.name,
        sender_handle: seedClient.email ?? seedClient.phone ?? null,
        recipient: seedClient.email ?? seedClient.phone ?? "@client",
        is_manual: false,
        created_at: minutesAgo(a.minutesAgo),
        updated_at: minutesAgo(a.minutesAgo),
        outgoing: [],
        has_draft: false,
      };
    });

    const newCount = apps.filter((a) => a.is_new).length;
    const unseen = apps.filter((a) => a.is_unseen).length;
    const channelsOfClient = Array.from(new Set(seedClient.channels));

    const client: Client = {
      id: clientId,
      name: seedClient.name,
      phone: seedClient.phone ?? null,
      phone_masked: seedClient.phone ? "+7 *** ** " + seedClient.phone.slice(-2) : null,
      email: seedClient.email ?? null,
      email_masked: seedClient.email ? `${seedClient.email[0]}***@${seedClient.email.split("@")[1]}` : null,
      company: seedClient.company ?? null,
      city: seedClient.city ?? null,
      tags: seedClient.tags ?? [],
      is_merged: Boolean(seedClient.merged),
      merged_from: seedClient.merged ? apps.map((a) => a.id) : [],
      merged_channels: seedClient.merged ? channelsOfClient : channelsOfClient.slice(0, 1),
      merge_group_id: seedClient.merged ? `merge-${clientId}` : null,
      priority: seedClient.priority,
      status: seedClient.status,
      source: channelsOfClient[0],
      responsible: null,
      created_at: daysAgo(20 - index),
      updated_at: minutesAgo(12),
      last_activity: apps.reduce((latest, a) => (a.created_at > latest ? a.created_at : latest), apps[0]?.created_at ?? daysAgo(1)),
      app_count: apps.length,
      new_count: newCount,
      unseen_count: unseen,
      channel_types: channelsOfClient,
      is_archive_only: newCount === 0,
    };

    clients.push(client);
    applications.push(...apps);

    details.set(clientId, {
      client,
      applications: apps,
      merge_log: seedClient.merged
        ? [
            {
              id: `merge-log-${clientId}`,
              method: "hard_key",
              score: null,
              reason: "совпал телефон",
              created_at: minutesAgo(40),
              application_ids: apps.map((a) => a.id),
            },
          ]
        : [],
      drafts: [],
    });

    apps.forEach((a) => {
      events.push({
        id: uid("ev"),
        office_id: salesId,
        desk_id: offices[0].desks[0].id,
        application_id: a.id,
        client_id: clientId,
        action: a.is_historical
          ? "skipped_duplicate"
          : seedClient.merged && a !== apps[0]
            ? "merged_hard_key"
            : "created_client",
        detail: a.is_historical
          ? "архивное сообщение — уведомление не отправлялось"
          : seedClient.merged && a !== apps[0]
            ? `присоединено к клиенту «${seedClient.name}»: совпал телефон`
            : "создан новый клиент",
        created_at: a.created_at,
      });
    });
  });

  // Recompute office stats from the seeded data.
  const store: Store = { offices, clients, applications, details, channels, events };
  recompute(store);
  return store;
}

function recompute(store: Store) {
  for (const office of store.offices) {
    const deskIds = new Set(office.desks.map((d) => d.id));
    const officeApps = store.applications.filter((a) =>
      store.events.some((e) => e.application_id === a.id && e.office_id === office.id),
    );
    const clientIds = new Set(officeApps.map((a) => a.client_id));
    office.stats = {
      desks: office.desks.length,
      active_desks: office.desks.filter((d) => d.status === "working").length,
      clients: clientIds.size,
      applications: officeApps.length,
      new_count: officeApps.filter((a) => a.is_new).length,
      archive_count: officeApps.filter((a) => a.is_historical).length,
      merged_clients: store.clients.filter((c) => c.is_merged && clientIds.has(c.id)).length,
      queue_depth: office.desks.reduce((n, d) => n + d.queue_depth, 0),
    };
    void deskIds;
  }
}

const store: Store = seed();

// ---------------------------------------------------------------------------
// Derived read models
// ---------------------------------------------------------------------------

function summaries(): OfficeSummary[] {
  return store.offices.map((o) => ({
    id: o.id,
    name: o.name,
    description: o.description,
    color: o.color,
    status: o.status,
    stats: o.stats,
    director_name: o.director?.name ?? "Директор",
    desk_names: o.desks.map((d) => d.name),
  }));
}

function overview(): OfficesOverview {
  const totals = emptyStats();
  for (const o of store.offices) {
    totals.desks += o.stats.desks;
    totals.active_desks += o.stats.active_desks;
    totals.clients += o.stats.clients;
    totals.applications += o.stats.applications;
    totals.new_count += o.stats.new_count;
    totals.archive_count += o.stats.archive_count;
    totals.merged_clients += o.stats.merged_clients;
    totals.queue_depth += o.stats.queue_depth;
  }
  return {
    offices: store.offices.length,
    desks: totals.desks,
    working_desks: totals.active_desks,
    queue_depth: totals.queue_depth,
    totals,
    ai_enabled: false,
  };
}

function stats(): GlobalStats {
  return {
    clients: store.clients.length,
    applications: store.applications.length,
    new_count: store.applications.filter((a) => a.is_new).length,
    archive_count: store.applications.filter((a) => a.is_historical).length,
    unseen_count: store.applications.filter((a) => a.is_unseen).length,
    merged_clients: store.clients.filter((c) => c.is_merged).length,
    drafts: 0,
    channels: store.channels.length,
  };
}

function bootstrap(): Bootstrap {
  return {
    version: "1.2.0",
    api_base: "demo",
    token: "demo",
    accounts_dir: "accounts/",
    db_path: "data/officemind.sqlite3",
    ai_enabled: false,
    ai_key_masked: null,
    settings,
    stats: stats(),
    channels: store.channels,
    sync_states: store.channels.map(
      (c): SyncState => ({
        channel_id: c.id,
        channel_type: c.channel_type,
        display_name: c.display_name,
        baseline_ts: c.baseline_ts,
        first_sync_done: true,
        archive_depth_days: 30,
        last_scan_at: c.last_scan_at,
        last_seen_ts: minutesAgo(4),
        new_count: store.applications.filter((a) => a.channel_id === c.id && a.is_new).length,
        archive_count: store.applications.filter((a) => a.channel_id === c.id && a.is_historical).length,
      }),
    ),
    authors: {
      names: ["Роман Агафонов", "Колесико"],
      tagline: "Сделано с ❤️ для офисной автоматизации",
      license: "AGPLv3/GPLv3 (публичная версия) · коммерческая лицензия по договору",
      commercial_contact: "diecorporationsdie@gmail.com",
    },
    offices: summaries(),
  };
}

function findOffice(id: string): Office {
  return store.offices.find((o) => o.id === id) ?? store.offices[0];
}

// ---------------------------------------------------------------------------
// The demo client — same surface as the real `api` object
// ---------------------------------------------------------------------------

export const demoApi = {
  bootstrap: async () => bootstrap(),

  // --- offices ---
  listOffices: async () => summaries(),
  officesOverview: async () => overview(),
  getOffice: async (id: string) => findOffice(id),
  createOffice: async (body: { name: string; description?: string; color?: string }) => {
    const id = uid("office");
    const office: Office = {
      id,
      name: body.name,
      description: body.description ?? null,
      color: body.color ?? "plasma",
      status: "idle",
      auto_merge: true,
      created_at: now(),
      updated_at: now(),
      stats: emptyStats(),
      desks: [],
      director: makeDirector(id),
    };
    store.offices.push(office);
    recompute(store);
    return office;
  },
  patchOffice: async (id: string, body: Record<string, unknown>) => {
    const office = findOffice(id);
    Object.assign(office, body);
    office.updated_at = now();
    recompute(store);
    return office;
  },
  deleteOffice: async (id: string) => {
    store.offices = store.offices.filter((o) => o.id !== id);
    recompute(store);
    return { ok: true };
  },
  officeEvents: async (id: string, limit = 50) =>
    store.events.filter((e) => e.office_id === id).slice(0, limit),
  runOffice: async (id: string) => {
    const office = findOffice(id);
    office.desks.forEach((d) => {
      d.status = "idle";
      d.queue_depth = 0;
      d.last_run_at = now();
    });
    recompute(store);
    return { scanned: 0, new_count: 0, archive_count: 0, duplicates: 0, errors: [] };
  },
  getDirector: async (officeId: string) => findOffice(officeId).director!,
  patchDirector: async (officeId: string, body: Record<string, unknown>) => {
    const office = findOffice(officeId);
    const director = office.director!;
    Object.assign(director, body);
    const labels: Record<string, string> = {
      hard_keys_only: "Только жёсткие ключи",
      hard_keys_then_semantic: "Жёсткие ключи + семантика",
      never: "Не склеивать",
    };
    director.strategy_label = labels[director.merge_strategy] ?? director.strategy_label;
    return director;
  },
  directorReport: async (officeId: string) => {
    const office = findOffice(officeId);
    const events = store.events.filter((e) => e.office_id === officeId);
    const actions: Record<string, number> = {};
    events.forEach((e) => {
      actions[e.action] = (actions[e.action] ?? 0) + 1;
    });
    return {
      office: { id: office.id, name: office.name, status: office.status },
      director: office.director!,
      stats: office.stats,
      actions,
      events: events.slice(0, 50),
    };
  },

  listDesks: async (officeId: string) => findOffice(officeId).desks,
  createDesk: async (
    officeId: string,
    body: { name: string; channel_id?: string; task?: string; input_kinds?: InputKind[] },
  ) => {
    const office = findOffice(officeId);
    const channel = store.channels.find((c) => c.id === body.channel_id);
    const kinds = body.input_kinds ?? [];
    const desk = makeDesk(
      officeId,
      body.name,
      body.task ?? "",
      (channel?.channel_type ?? "telegram") as "telegram",
      kinds,
      "idle",
      0,
      0,
    );
    desk.channel_id = body.channel_id ?? null;
    desk.account_name = channel?.display_name ?? null;
    office.desks.push(desk);
    recompute(store);
    return desk;
  },
  getDesk: async (id: string) => {
    for (const o of store.offices) {
      const d = o.desks.find((x) => x.id === id);
      if (d) return d;
    }
    throw new Error("desk not found");
  },
  patchDesk: async (id: string, body: Record<string, unknown>) => {
    for (const o of store.offices) {
      const d = o.desks.find((x) => x.id === id);
      if (d) {
        Object.assign(d, body);
        recompute(store);
        return d;
      }
    }
    throw new Error("desk not found");
  },
  deleteDesk: async (id: string) => {
    for (const o of store.offices) {
      o.desks = o.desks.filter((d) => d.id !== id);
    }
    recompute(store);
    return { ok: true };
  },
  runDesk: async (id: string) => {
    for (const o of store.offices) {
      const d = o.desks.find((x) => x.id === id);
      if (d) {
        d.status = "idle";
        d.queue_depth = 0;
        d.last_run_at = now();
      }
    }
    recompute(store);
    return { scanned: 0, new_count: 0, archive_count: 0, duplicates: 0, errors: [] };
  },
  previewDesk: async (id: string) => {
    const desk = await demoApi.getDesk(id);
    return { desk, contract: { desk_id: "string", is_historical: "bool" } };
  },

  // --- settings ---
  getSettings: async () => ({ settings, ai_enabled: false, ai_key_masked: null }),
  putSettings: async (next: AppSettings) => ({ ok: true, settings: next }),
  setAiKey: async () => ({ ok: false, ai_enabled: false, masked: "" }),
  deleteAiKey: async () => ({ ok: true, ai_enabled: false }),
  testAiKey: async () => ({ ok: false, error: "Демо-режим: DeepSeek не подключён" }),
  storageInfo: async () => ({
    accounts_dir: "accounts/",
    db_path: "data/officemind.sqlite3",
    db_size: 1_240_000,
    accounts_size: 48_000,
  }),
  clearCache: async () => ({ ok: true }),
  eraseAll: async () => ({ ok: true }),

  // --- channels ---
  listChannels: async () => store.channels,
  createChannel: async () => store.channels[0],
  patchChannel: async (id: string, body: Record<string, unknown>) => {
    const ch = store.channels.find((c) => c.id === id);
    if (ch) Object.assign(ch, body);
    return ch ?? store.channels[0];
  },
  deleteChannel: async () => ({ ok: true }),
  checkChannel: async () => ({ ok: true, online: true }),
  syncChannel: async () => ({ scanned: 0, new_count: 0, archive_count: 0, duplicates: 0, errors: [] }),
  importChannelFiles: async (_id: string, files: string[]) => ({
    ok: true,
    imported: files.map((f) => ({ file: f, ok: true })),
  }),
  channelFolder: async () => ({ path: "accounts/", exists: true }),

  // --- sync ---
  syncStates: async () => bootstrap().sync_states,
  shiftBaseline: async () => ({ ok: true, shifted: store.channels.length }),
  reprocessWithAi: async () => ({ ok: false, updated: 0, failed: 0 }),
  scanAll: async () => ({ scanned: 0, new_count: 0, archive_count: 0, duplicates: 0, errors: [] }),

  // --- CRM ---
  listClients: async (params: {
    filter?: string;
    q?: string;
    sort?: string;
    limit?: number;
    offset?: number;
  }) => {
    const filter = params.filter ?? "all_new";
    const q = (params.q ?? "").trim().toLowerCase();
    let rows = [...store.clients];

    if (filter === "all_new" || filter === "new") rows = rows.filter((c) => c.new_count > 0);
    if (filter === "in_progress") rows = rows.filter((c) => c.status === "in_progress");
    if (filter === "merged") rows = rows.filter((c) => c.is_merged);
    if (filter === "hot") rows = rows.filter((c) => c.priority === "high");
    if (filter === "archive") rows = rows.filter((c) => c.is_archive_only);

    if (q) {
      rows = rows.filter(
        (c) =>
          c.name.toLowerCase().includes(q) ||
          (c.email ?? "").toLowerCase().includes(q) ||
          (c.phone ?? "").includes(q) ||
          c.tags.some((t) => t.toLowerCase().includes(q)),
      );
    }

    if (params.sort === "alpha") rows.sort((a, b) => a.name.localeCompare(b.name, "ru"));
    else if (params.sort === "count") rows.sort((a, b) => b.app_count - a.app_count);
    else rows.sort((a, b) => b.last_activity.localeCompare(a.last_activity));

    const limit = params.limit ?? 100;
    return { clients: rows.slice(0, limit), total: rows.length, limit, offset: 0 };
  },
  getClient: async (id: string) => {
    const detail = store.details.get(id);
    if (!detail) throw new Error("client not found");
    return detail;
  },
  patchClient: async (id: string, body: Record<string, unknown>) => {
    const client = store.clients.find((c) => c.id === id);
    if (client) {
      Object.assign(client, body);
      client.updated_at = now();
      const detail = store.details.get(id);
      if (detail) detail.client = client;
    }
    return client;
  },
  markClientSeen: async (id: string) => {
    const client = store.clients.find((c) => c.id === id);
    if (client) {
      client.unseen_count = 0;
      const detail = store.details.get(id);
      detail?.applications.forEach((a) => {
        a.is_unseen = false;
      });
    }
    return { ok: true };
  },
  mergeClients: async (targetId: string) => ({ ok: true, client_id: targetId, channels: [] }),

  // --- applications ---
  getApplication: async (id: string) => {
    const app = store.applications.find((a) => a.id === id);
    if (!app) throw new Error("application not found");
    return app;
  },
  patchApplication: async (id: string, body: Record<string, unknown>) => {
    const app = store.applications.find((a) => a.id === id);
    if (app) Object.assign(app, body);
    return app!;
  },
  setNovelty: async (id: string, kind: "new" | "historical") => {
    const app = store.applications.find((a) => a.id === id);
    if (app) {
      app.is_historical = kind === "historical";
      app.is_new = kind === "new";
      app.source_kind = kind === "historical" ? "historical" : "new";
      app.status = kind === "historical" ? "archive" : "new";
      const detail = store.details.get(app.client_id);
      if (detail) {
        const newCount = detail.applications.filter((a) => a.is_new).length;
        detail.client.new_count = newCount;
        detail.client.is_archive_only = newCount === 0;
      }
    }
    return app!;
  },
  applicationSources: async (id: string) => {
    const app = store.applications.find((a) => a.id === id);
    if (!app) return [];
    return [
      {
        channel: app.channel_type,
        account_ref: app.account_ref,
        external_message_id: app.external_message_id,
        external_thread_id: app.external_thread_id,
        sender_name: app.sender_name,
        sender_handle: app.sender_handle,
        body: app.raw_text,
        timestamp: app.created_at,
        novelty_reason: app.is_historical ? "older_than_baseline" : "after_baseline",
        is_historical: app.is_historical,
        reply_context: {
          channel: app.channel_type,
          account_ref: app.account_ref,
          external_thread_id: app.external_thread_id,
          reply_to_external_id: app.external_message_id,
          recipient: app.recipient,
          account_label: app.account_label,
          is_historical: app.is_historical,
        },
      },
    ];
  },
  applicationAiLog: async (id: string) => {
    const app = store.applications.find((a) => a.id === id);
    if (!app) return [];
    return [
      {
        id: "ai-1",
        stage: "classify+extract",
        created_at: app.created_at,
        ok: true,
        error: null,
        request: null,
        response: {
          classification: {
            is_request: app.category === "request",
            confidence: app.ai_confidence,
            category: app.category,
            urgency: app.urgency,
          },
          extraction: {
            name: app.sender_name,
            phone: null,
            email: app.sender_handle,
            request_summary: app.summary,
          },
          model: "deepseek-chat",
        },
      },
    ];
  },
  replyContext: async (id: string) => {
    const app = store.applications.find((a) => a.id === id);
    if (!app) throw new Error("application not found");
    const detail = store.details.get(app.client_id);
    const options =
      detail?.applications.map((a) => ({
        application_id: a.id,
        channel_type: a.channel_type,
        channel_label: a.channel_label,
        account_ref: a.account_ref,
        account_label: a.account_label,
        recipient: a.recipient,
        is_historical: a.is_historical,
      })) ?? [];
    return {
      application_id: app.id,
      channel_type: app.channel_type,
      channel_label: app.channel_label,
      channel_icon: { telegram: "📨", mailru: "📬", gmailcom: "✉️", whatsapp: "💬", max: "🟣" }[app.channel_type],
      account_ref: app.account_ref,
      account_label: app.account_label,
      recipient: app.recipient,
      external_thread_id: app.external_thread_id ?? "",
      reply_to_external_id: app.external_message_id ?? "",
      is_historical: app.is_historical,
      channel_online: true,
      channel_active: true,
      options,
    };
  },
  suggestReply: async () => ({ ok: false, draft: "" }),

  // --- drafts ---
  saveDraft: async () => ({ ok: true, updated_at: now() }),
  deleteDraft: async () => ({ ok: true }),

  // --- outbound (simulated) ---
  sendReply: async (body: {
    application_id: string;
    body: string;
    override_channel?: string;
  }) => {
    const app = store.applications.find((a) => a.id === body.application_id);
    if (!app) throw new Error("application not found");
    const message = {
      id: uid("out"),
      body: body.body,
      status: "sent" as const,
      error: null,
      channel_type: app.channel_type,
      account_ref: app.account_ref,
      sent_at: now(),
      created_at: now(),
      external_id: uid("ext"),
    };
    app.outgoing.push(message);
    app.has_draft = false;
    app.status = "answered";
    const detail = store.details.get(app.client_id);
    if (detail) {
      const target = detail.applications.find((a) => a.id === app.id);
      if (target) {
        target.outgoing.push(message);
        target.status = "answered";
      }
    }
    return {
      message_id: message.id,
      status: "sent" as const,
      external_id: message.external_id,
      channel: app.channel_type,
      recipient: app.recipient,
      account_ref: app.account_ref,
      is_historical: app.is_historical,
      error: null,
      sent_at: message.sent_at,
    };
  },
  retryReply: async () => {
    throw new Error("Демо-режим: повтор не требуется");
  },

  // --- inbox ---
  listInbox: async () => [],
  promoteInbox: async () => ({ ok: true, application_id: "", client_id: "" }),

  // --- export ---
  exportCrm: async () => JSON.stringify(store.clients, null, 2),
};

export type DemoApi = typeof demoApi;
