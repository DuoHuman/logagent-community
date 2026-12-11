// Dev-only fixtures (VITE_MOCK=1). One synthetic working day pattern is
// replayed for every date, so hourly, daily and weekly views agree with each
// other. Never used in production builds.

import type { AppConfig, AppStatus, BasicUsage } from '../types';
import type { FocusMetrics, MetricsPoint } from '../contracts';
import type {
  Achievement,
  BreakRecord,
  BreakState,
  BreakStats,
  BreaksConfig,
  CalendarItem,
  Category,
  CategoryRule,
  DayReview,
  LabelSplit,
  Profile,
  Timeline,
  TimelineSession,
  UncategorizedItem,
  UsagePoint,
  WidgetState,
} from '../contracts';
import { addDays, isoDate, startOfDay, startOfWeek } from '../../lib/time';

export const MOCK_CATEGORIES: Category[] = [
  { id: 1, name: 'Development', description: 'Software development and coding', color: '#10B981', label: 'productive', is_starter: true, rule_count: 9 },
  { id: 2, name: 'Design', description: 'Graphic design and UI/UX work', color: '#8B5CF6', label: 'productive', is_starter: true, rule_count: 4 },
  { id: 3, name: 'Writing', description: 'Documentation and content creation', color: '#06B6D4', label: 'productive', is_starter: true, rule_count: 5 },
  { id: 4, name: 'Research', description: 'Research and learning activities', color: '#F59E0B', label: 'neutral', is_starter: true, rule_count: 3 },
  { id: 6, name: 'Communication', description: 'Chat, mail and calls', color: '#3B82F6', label: 'neutral', is_starter: true, rule_count: 6 },
  { id: 9, name: 'Video', description: 'Video platforms and streaming', color: '#EF4444', label: 'distractive', is_starter: true, rule_count: 5 },
  { id: 7, name: 'Social', description: 'Social networks', color: '#EC4899', label: 'distractive', is_starter: true, rule_count: 4 },
];

export const MOCK_RULES: CategoryRule[] = [
  { id: 1, category_id: 1, rule_type: 'app', pattern: 'code.exe', priority: 10, is_active: true, is_starter: true },
  { id: 2, category_id: 1, rule_type: 'app', pattern: 'WindowsTerminal.exe', priority: 10, is_active: true, is_starter: true },
  { id: 3, category_id: 1, rule_type: 'domain', pattern: 'github.com', priority: 10, is_active: true, is_starter: true },
  { id: 4, category_id: 2, rule_type: 'app', pattern: 'Figma.exe', priority: 10, is_active: true, is_starter: true },
  { id: 5, category_id: 3, rule_type: 'exe', pattern: 'WINWORD.EXE', priority: 10, is_active: true, is_starter: true },
  { id: 6, category_id: 6, rule_type: 'app', pattern: 'Telegram.exe', priority: 10, is_active: true, is_starter: true },
  { id: 7, category_id: 9, rule_type: 'domain', pattern: 'youtube.com', priority: 10, is_active: true, is_starter: true },
  { id: 8, category_id: 4, rule_type: 'domain', pattern: 'developer.mozilla.org', priority: 100, is_active: true, is_starter: false },
  { id: 9, category_id: 3, rule_type: 'window_title', pattern: 'Release notes', priority: 100, is_active: false, is_starter: false },
];

type Seg = [startMin: number, endMin: number, app: string, domain: string | null, cat: number | null, title: string];

// Minutes from local midnight.
const WORKDAY: Seg[] = [
  [8 * 60 + 50, 9 * 60 + 20, 'Telegram.exe', null, 6, 'Team chat'],
  [9 * 60 + 20, 10 * 60 + 45, 'code.exe', null, 1, 'usage.rs - logagent-community'],
  [10 * 60 + 45, 11 * 60 + 5, 'firefox.exe', 'github.com', 1, 'Pull request review'],
  [11 * 60 + 5, 11 * 60 + 40, 'firefox.exe', 'developer.mozilla.org', 4, 'CSS reference'],
  [11 * 60 + 40, 12 * 60 + 30, 'code.exe', null, 1, 'App.tsx - ui'],
  [13 * 60 + 25, 13 * 60 + 50, 'firefox.exe', 'youtube.com', 9, 'Video'],
  [13 * 60 + 50, 15 * 60 + 10, 'Figma.exe', null, 2, 'Settings screen'],
  [15 * 60 + 10, 15 * 60 + 35, 'WINWORD.EXE', null, 3, 'Release notes.docx'],
  [15 * 60 + 35, 16 * 60 + 50, 'code.exe', null, 1, 'contracts.ts - ui'],
  [16 * 60 + 50, 17 * 60 + 5, 'firefox.exe', 'reddit.com', 7, 'Front page'],
  [17 * 60 + 5, 17 * 60 + 45, 'mystery.exe', null, null, 'Untitled'],
];
// Away periods.
const WORKDAY_AFK: [number, number][] = [
  [12 * 60 + 30, 13 * 60 + 25],
  [16 * 60 + 10, 16 * 60 + 20],
];
const WEEKEND: Seg[] = [
  [11 * 60, 11 * 60 + 40, 'firefox.exe', 'youtube.com', 9, 'Video'],
  [11 * 60 + 40, 12 * 60 + 10, 'Telegram.exe', null, 6, 'Family'],
];

function plan(day: Date): { segs: Seg[]; afk: [number, number][] } {
  const dow = day.getDay();
  return dow === 0 || dow === 6 ? { segs: WEEKEND, afk: [] } : { segs: WORKDAY, afk: WORKDAY_AFK };
}

interface AbsSeg {
  start: number;
  end: number;
  app: string;
  domain: string | null;
  cat: number | null;
  title: string;
}

/** Absolute segments on every day that overlaps [start, end), capped at "now". */
function segmentsIn(start: number, end: number): { segs: AbsSeg[]; afk: [number, number][] } {
  const now = Date.now();
  const segs: AbsSeg[] = [];
  const afk: [number, number][] = [];
  for (let d = startOfDay(new Date(start)); d.getTime() < end; d = addDays(d, 1)) {
    const at = (min: number) => {
      const x = new Date(d);
      x.setMinutes(min);
      return x.getTime();
    };
    const p = plan(d);
    for (const [a, b, app, domain, cat, title] of p.segs) {
      const s = at(a);
      const e = Math.min(at(b), now);
      if (e > s) segs.push({ start: s, end: e, app, domain, cat: overridden(app, domain, cat), title });
    }
    for (const [a, b] of p.afk) {
      const s = at(a);
      const e = Math.min(at(b), now);
      if (e > s) afk.push([s, e]);
    }
  }
  return { segs, afk };
}

/** Categories assigned in this session through assign_category. */
export const MOCK_ASSIGNED = { app: new Map<string, number>(), domain: new Map<string, number>() };

export function mockKey(kind: 'app' | 'domain', value: string): string {
  const v = value.trim().toLowerCase();
  if (kind === 'domain') return v.replace(/^www\./, '');
  const base = v.replace(/\\/g, '/').split('/').pop() ?? v;
  return base.replace(/\.exe$/, '').replace(/\.app$/, '');
}

function overridden(app: string, domain: string | null, cat: number | null): number | null {
  if (domain) {
    const d = MOCK_ASSIGNED.domain.get(mockKey('domain', domain));
    if (d !== undefined) return d;
  }
  return MOCK_ASSIGNED.app.get(mockKey('app', app)) ?? cat;
}

function dominant(m: Map<number | null, number> | undefined): number | null {
  let best: number | null = null;
  let most = -1;
  for (const [id, ms] of m ?? []) if (ms > most) [best, most] = [id, ms];
  return best;
}

function clip(a: number, b: number, start: number, end: number): number {
  return Math.max(0, Math.min(b, end) - Math.max(a, start));
}

function catOf(id: number | null): { name: string; color: string; label: Category['label'] | 'uncategorized' } {
  const c = MOCK_CATEGORIES.find((x) => x.id === id);
  return c ? { name: c.name, color: c.color, label: c.label } : { name: 'Uncategorized', color: '#6B7280', label: 'uncategorized' };
}

function sortedEntries(m: Map<string, number>): [string, number][] {
  return [...m.entries()].filter(([, v]) => v > 0).sort((x, y) => y[1] - x[1] || x[0].localeCompare(y[0]));
}

export function mockBasicUsage(start: number, end: number): BasicUsage {
  const { segs, afk } = segmentsIn(start, end);
  const byApp = new Map<string, number>();
  const byDomain = new Map<string, number>();
  const byCat = new Map<number | null, number>();
  const cats = new Map<string, Map<number | null, number>>();
  const bump = (key: string, cat: number | null, ms: number) => {
    const m = cats.get(key) ?? new Map<number | null, number>();
    m.set(cat, (m.get(cat) ?? 0) + ms);
    cats.set(key, m);
  };
  let active = 0;
  for (const s of segs) {
    const ms = clip(s.start, s.end, start, end);
    if (ms <= 0) continue;
    active += ms;
    byApp.set(s.app, (byApp.get(s.app) ?? 0) + ms);
    bump(`a:${s.app}`, s.cat, ms);
    if (s.domain) {
      byDomain.set(s.domain, (byDomain.get(s.domain) ?? 0) + ms);
      bump(`d:${s.domain}`, s.cat, ms);
    }
    byCat.set(s.cat, (byCat.get(s.cat) ?? 0) + ms);
  }
  const afkMs = afk.reduce((sum, [a, b]) => sum + clip(a, b, start, end), 0);
  return {
    start,
    end,
    active_ms: active,
    afk_ms: afkMs,
    by_app: sortedEntries(byApp).map(([app, duration_ms]) => ({ app, duration_ms, category_id: dominant(cats.get(`a:${app}`)) })),
    by_domain: sortedEntries(byDomain).map(([domain, duration_ms]) => ({ domain, duration_ms, category_id: dominant(cats.get(`d:${domain}`)) })),
    by_category: [...byCat.entries()]
      .filter(([, v]) => v > 0)
      .sort((x, y) => y[1] - x[1])
      .map(([id, duration_ms]) => ({ category_id: id, name: catOf(id).name, color: catOf(id).color, duration_ms })),
  };
}

function split(start: number, end: number): LabelSplit {
  const out: LabelSplit = { productive_ms: 0, neutral_ms: 0, distractive_ms: 0, uncategorized_ms: 0 };
  for (const s of segmentsIn(start, end).segs) {
    const ms = clip(s.start, s.end, start, end);
    out[`${catOf(s.cat).label}_ms` as keyof LabelSplit] += ms;
  }
  return out;
}

export function mockTimeline(start: number, end: number): Timeline {
  const { segs, afk } = segmentsIn(start, end);
  const now = Date.now();
  const sessions: TimelineSession[] = segs
    .map((s) => {
      const a = Math.max(s.start, start);
      const b = Math.min(s.end, end);
      const c = catOf(s.cat);
      return {
        start: a,
        end: b,
        app: s.app,
        domain: s.domain,
        title: s.title,
        category_id: s.cat,
        category_name: c.name,
        color: c.color,
        label: c.label,
        active_ms: b - a,
        segment_count: 1 + ((b - a) / 600000) | 0,
        live: s.end >= now - 1000,
      };
    })
    .filter((s) => s.end > s.start);
  const hours = [];
  for (let h = new Date(start); h.getTime() < end; h = new Date(h.getTime()), h.setHours(h.getHours() + 1)) {
    const hs = h.getTime();
    const he = new Date(hs);
    he.setHours(he.getHours() + 1);
    const u = mockBasicUsage(hs, he.getTime());
    hours.push({ start: hs, active_ms: u.active_ms, by_category: u.by_category.map((c) => ({ category_id: c.category_id, ms: c.duration_ms })) });
  }
  const ids = [...new Set(sessions.map((s) => s.category_id))];
  return {
    start,
    end,
    merge_gap_ms: 60000,
    sessions,
    away: afk.map(([a, b]) => ({ start: a, end: b, ongoing: false })),
    hours,
    legend: ids.map((id) => ({ category_id: id, ...catOf(id) })),
  };
}

export function mockUsageSeries(startDate: string, endDate: string, group: string): UsagePoint[] {
  const parse = (d: string) => {
    const [y, m, dd] = d.split('-').map(Number);
    return new Date(y, m - 1, dd);
  };
  const out: UsagePoint[] = [];
  const last = parse(endDate);
  let d = group === 'week' ? startOfWeek(parse(startDate)) : parse(startDate);
  while (d <= last) {
    const next = addDays(d, group === 'week' ? 7 : 1);
    const u = mockBasicUsage(d.getTime(), next.getTime());
    out.push({ period: isoDate(d), start: d.getTime(), end: next.getTime(), active_ms: u.active_ms, afk_ms: u.afk_ms, ...split(d.getTime(), next.getTime()) });
    d = next;
  }
  return out;
}

const PLANNED: [number, number, string, number | null][] = [
  [9 * 60 + 30, 11 * 60, 'Focus: storage layer', 1],
  [14 * 60, 15 * 60, 'Design review', 2],
];

export function mockCalendarItems(start: number, end: number): CalendarItem[] {
  const out: CalendarItem[] = [];
  for (let d = startOfDay(new Date(start)); d.getTime() < end; d = addDays(d, 1)) {
    if (d.getDay() === 0 || d.getDay() === 6) continue;
    const at = (min: number) => {
      const x = new Date(d);
      x.setMinutes(min);
      return x.getTime();
    };
    PLANNED.forEach(([a, b, title, cat], i) =>
      out.push({
        kind: 'planned', id: i + 1, title, start: at(a), end: at(b), all_day: false, category_id: cat,
        color: catOf(cat).color, recurrence: 'weekdays', notes: null, location: null, source_name: null,
      }),
    );
    if (d.getDay() === 3) {
      out.push({
        kind: 'imported', id: 1, title: 'Team sync', start: at(16 * 60 + 30), end: at(17 * 60), all_day: false, category_id: null,
        color: '#6B7280', recurrence: 'rrule', notes: null, location: 'Room 2', source_name: 'Work',
      });
    }
  }
  return out.filter((i) => i.end > start && i.start < end);
}

export function mockDayReview(date: string): DayReview {
  const [y, m, dd] = date.split('-').map(Number);
  const d = new Date(y, m - 1, dd);
  const s = d.getTime();
  const e = addDays(d, 1).getTime();
  const u = mockBasicUsage(s, e);
  const tl = mockTimeline(s, e).sessions;
  return {
    date,
    start: s,
    end: e,
    active_ms: u.active_ms,
    afk_ms: u.afk_ms,
    first_activity: tl[0]?.start ?? null,
    last_activity: tl[tl.length - 1]?.end ?? null,
    top_apps: u.by_app.slice(0, 5),
    top_categories: u.by_category.slice(0, 5).map((c) => ({ ...c, label: catOf(c.category_id).label })),
    split: split(s, e),
    calendar: mockCalendarItems(s, e),
    note: null,
    breaks: null,
  };
}

export function mockUncategorized(start: number, end: number): UncategorizedItem[] {
  const ms = mockBasicUsage(start, end).by_app.find((a) => a.app === 'mystery.exe')?.duration_ms ?? 0;
  return ms > 0 ? [{ kind: 'app', key: 'mystery', display: 'mystery.exe', duration_ms: ms, event_count: 3 }] : [];
}

export const MOCK_STATUS: AppStatus = {
  recorder: {
    platform_supported: true,
    paused: false,
    away: false,
    current_app: 'code.exe',
    current_since: Date.now() - 23 * 60000,
    fullscreen: false,
  },
  activitywatch: { enabled: true, port: 5600, listening: true, error: null, port_busy: false, extension_port: 5600 },
  autostart: false,
  data_dir: 'C:\\Users\\demo\\AppData\\Local\\LogAgentCommunity',
};

export const MOCK_BREAKS_CONFIG: BreaksConfig = {
  enabled: true,
  micro: { enabled: true, interval_secs: 20 * 60, duration_secs: 20 },
  short: { enabled: true, interval_secs: 60 * 60, duration_secs: 5 * 60 },
  long: { enabled: true, interval_secs: 120 * 60, duration_secs: 15 * 60 },
  warning_secs: 60,
  postpone_secs: 5 * 60,
  max_postpones: 2,
  quiet_in_fullscreen: true,
  sounds: true,
  dnd: { enabled: false, until: null },
  fullscreen: { micro: false, short: true, long: true },
};

export const MOCK_CONFIG: AppConfig = {
  tracking: { enabled: true, poll_interval_ms: 1000, afk_threshold_secs: 180, flush_interval_secs: 300 },
  privacy: {
    record_window_titles: true,
    record_urls: true,
    ignored_apps: ['KeePassXC.exe'],
    masked_title_apps: ['Telegram.exe', 'OUTLOOK.EXE'],
  },
  activitywatch: { enabled: true, port: 5600 },
  autostart: false,
  start_minimized: true,
  breaks: MOCK_BREAKS_CONFIG,
  gamification: { enabled: true, streak_min_active_minutes: 60 },
  onboarding_completed: false,
  language: 'system',
};

/** A break state that counts down from page load. */
const T0 = Date.now();
export function mockBreakState(dnd: { enabled: boolean; until: number | null }): BreakState {
  const now = Date.now();
  const startsAt = T0 + 12 * 60000 + 30000;
  const left = Math.max(0, Math.round((startsAt - now) / 1000));
  const worked = 7 * 60 + 30 + Math.round((now - T0) / 1000);
  const kinds = (['micro', 'short', 'long'] as const).map((k) => {
    const c = MOCK_BREAKS_CONFIG[k];
    const active = Math.min(c.interval_secs, worked + (k === 'micro' ? 0 : 1800));
    return { kind: k, enabled: c.enabled, interval_secs: c.interval_secs, duration_secs: c.duration_secs, active_secs: active, seconds_remaining: c.interval_secs - active };
  });
  kinds[0].seconds_remaining = left;
  const dndActive = dnd.enabled && (dnd.until === null || now < dnd.until);
  return {
    enabled: true,
    paused: false,
    away: false,
    quiet: dndActive ? 'dnd' : null,
    kinds,
    upcoming: { kind: 'micro', scheduled_at: startsAt, starts_at: startsAt, starts_in_secs: left, warned: left <= 60, deferred: dndActive, postpone_count: 0, postpones_left: 2 },
    current: null,
    dnd,
    dnd_active: dndActive,
    sounds: true,
    fullscreen: MOCK_BREAKS_CONFIG.fullscreen,
  };
}

export function mockBreakHistory(start: number, end: number): BreakRecord[] {
  const out: BreakRecord[] = [];
  const outcomes: BreakRecord['outcome'][] = ['completed', 'completed', 'postponed', 'completed', 'skipped', 'finished_early'];
  const d = startOfDay(new Date(start));
  let id = 1;
  for (let i = 0; i < outcomes.length; i++) {
    const at = new Date(d);
    at.setHours(9 + i, 40);
    const t = at.getTime();
    if (t < start || t >= end || t > Date.now()) continue;
    const kind = i === 2 ? 'short' : 'micro';
    const planned = kind === 'short' ? 300 : 20;
    const started = outcomes[i] === 'completed' || outcomes[i] === 'finished_early';
    out.push({
      id: id++,
      kind,
      scheduled_at: t,
      started_at: started ? t : null,
      ended_at: t + (started ? (outcomes[i] === 'finished_early' ? planned * 500 : planned * 1000) : 0),
      outcome: outcomes[i],
      postpone_count: outcomes[i] === 'postponed' ? 2 : 0,
      planned_secs: planned,
    });
  }
  return out;
}

export function mockBreakStats(start: number, end: number): BreakStats {
  const rows = mockBreakHistory(start, end);
  const count = (o: BreakRecord['outcome']) => rows.filter((r) => r.outcome === o).length;
  const completed = count('completed');
  return {
    total: rows.length,
    completed,
    skipped: count('skipped'),
    postponed: count('postponed'),
    finished_early: count('finished_early'),
    postpones: rows.reduce((s, r) => s + r.postpone_count, 0),
    compliance: rows.length ? completed / rows.length : null,
    by_kind: (['micro', 'short', 'long'] as const).map((k) => ({
      kind: k,
      total: rows.filter((r) => r.kind === k).length,
      completed: rows.filter((r) => r.kind === k && r.outcome === 'completed').length,
    })),
  };
}

export function mockWidgetState(): WidgetState {
  const now = new Date();
  return {
    now: now.getTime(),
    active_ms_today: mockBasicUsage(startOfDay(now).getTime(), now.getTime()).active_ms,
    stretch_ms: 23 * 60000,
    stretch_since: now.getTime() - 23 * 60000,
    paused: false,
    away: false,
    current_app: 'code.exe',
  };
}

export const MOCK_PROFILE: Profile = {
  level: 4,
  xp: 1340,
  level_start_xp: 1000,
  next_level_xp: 1600,
  xp_into_level: 340,
  xp_to_next: 260,
  streak: 4,
  best_streak: 9,
  freezes: 1,
  max_freezes: 2,
  freezes_used: 1,
  today_active_minutes: 218,
  today_counts: true,
  streak_min_active_minutes: 60,
};

export const MOCK_ACHIEVEMENTS: Achievement[] = [
  { id: 'first_day', title: 'First day', description: 'Record one full day', xp: 50, target: 1, progress: 1, unlocked: true, unlocked_at: Date.now() - 6 * 86400000 },
  { id: 'breaks_10', title: 'Ten breaks', description: 'Complete ten breaks', xp: 100, target: 10, progress: 10, unlocked: true, unlocked_at: Date.now() - 2 * 86400000 },
  { id: 'streak_7', title: 'Week streak', description: 'Keep a streak for seven days', xp: 200, target: 7, progress: 4, unlocked: false, unlocked_at: null },
  { id: 'breaks_100', title: 'Hundred breaks', description: 'Complete one hundred breaks', xp: 500, target: 100, progress: 23, unlocked: false, unlocked_at: null },
];

/** Same formulas as db::metrics::compute (README, "How metrics are calculated"). */
export function mockFocusMetrics(start: number, end: number): FocusMetrics {
  const { segs, afk } = segmentsIn(start, end);
  const parts = segs
    .map((x) => ({ s: Math.max(x.start, start), e: Math.min(x.end, end), label: catOf(x.cat).label }))
    .filter((x) => x.e > x.s)
    .sort((a, b) => a.s - b.s);
  const m: FocusMetrics = {
    start, end, active_ms: 0, productive_ms: 0, neutral_ms: 0, distractive_ms: 0, uncategorized_ms: 0,
    productivity_score: null, uncategorized_pct: null, distraction_pct: null, focus_ms: 0, focus_pct: null,
    focus_blocks: 0, longest_focus_ms: 0, focus_min_minutes: 25, work_ms: 0, break_ms: 0, break_count: 0,
    ratio: null, minutes_per_break: null,
  };
  for (const p of parts) {
    const ms = p.e - p.s;
    m.active_ms += ms;
    if (p.label === 'productive') m.productive_ms += ms;
    else if (p.label === 'neutral') m.neutral_ms += ms;
    else if (p.label === 'distractive') m.distractive_ms += ms;
    else m.uncategorized_ms += ms;
  }
  const cat = m.active_ms - m.uncategorized_ms;
  const pctOf = (a: number, b: number) => (b > 0 ? (a * 100) / b : null);
  m.productivity_score = cat > 0 ? ((m.productive_ms + 0.5 * m.neutral_ms) * 100) / cat : null;
  m.uncategorized_pct = pctOf(m.uncategorized_ms, m.active_ms);
  m.distraction_pct = pctOf(m.distractive_ms, m.active_ms);
  let run: [number, number, number] | null = null;
  const close = () => {
    if (run && run[1] - run[0] >= 25 * 60000) {
      m.focus_blocks += 1;
      m.focus_ms += run[2];
      m.longest_focus_ms = Math.max(m.longest_focus_ms, run[1] - run[0]);
    }
    run = null;
  };
  for (const p of parts) {
    if (p.label === 'distractive') { close(); continue; }
    const r: [number, number, number] | null = run;
    const joins: boolean = r !== null && p.s - r[1] < 180000 && !afk.some(([a, b]) => a < p.s && b > r[1]);
    if (!joins) close();
    run = run && joins ? [run[0], Math.max(run[1], p.e), run[2] + (p.e - p.s)] : [p.s, p.e, p.e - p.s];
  }
  close();
  m.focus_pct = pctOf(m.focus_ms, m.active_ms);
  m.work_ms = m.active_ms;
  const breaks = mockBreakHistory(start, end).filter((b) => (b.outcome === 'completed' || b.outcome === 'finished_early') && b.started_at !== null);
  for (const b of breaks) {
    const ms = Math.min(b.ended_at, end) - Math.max(b.started_at!, start);
    if (ms > 0) { m.break_ms += ms; m.break_count += 1; }
  }
  if (m.break_ms > 0) {
    m.ratio = m.work_ms / m.break_ms;
    m.minutes_per_break = m.work_ms / 60000 / m.break_count;
  }
  return m;
}

export function mockMetricsSeries(startDate: string, endDate: string, group: string): MetricsPoint[] {
  return mockUsageSeries(startDate, endDate, group).map((p) => ({ period: p.period, ...mockFocusMetrics(p.start, p.end) }));
}
