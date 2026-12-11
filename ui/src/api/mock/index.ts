// Mock backend for VITE_MOCK=1. Loaded only through a dynamic import from
// ../invoke, so a production build does not contain it.

import type { Args } from '../invoke';
import { UnavailableError } from '../invoke';
import {
  MOCK_ACHIEVEMENTS,
  MOCK_ASSIGNED,
  MOCK_CATEGORIES,
  MOCK_CONFIG,
  MOCK_PROFILE,
  MOCK_RULES,
  MOCK_STATUS,
  mockBasicUsage,
  mockBreakHistory,
  mockBreakState,
  mockBreakStats,
  mockCalendarItems,
  mockDayReview,
  mockTimeline,
  mockUncategorized,
  mockUsageSeries,
  mockKey,
  mockFocusMetrics,
  mockMetricsSeries,
  mockWidgetState,
} from './fixtures';
import type { DndConfig } from '../contracts';
import type { BreakSettings, PrivacySettings } from '../types';

/** ?mock-aw=busy shows the "port is busy" state of the ActivityWatch API. */
function awBusy(): boolean {
  try {
    return new URLSearchParams(window.location.search).get('mock-aw') === 'busy';
  } catch {
    return false;
  }
}

const state = {
  status: awBusy()
    ? { ...structuredClone(MOCK_STATUS), activitywatch: { enabled: true, port: 5600, listening: false, error: 'address in use', port_busy: true, extension_port: 5600 } }
    : structuredClone(MOCK_STATUS),
  config: structuredClone(MOCK_CONFIG),
  dnd: { enabled: false, until: null } as DndConfig,
};

/** Commands listed in ?mock-off=a,b answer as if the backend lacked them. */
function disabled(cmd: string): boolean {
  try {
    const off = new URLSearchParams(window.location.search).get('mock-off');
    return off === '*' || (off ?? '').split(',').includes(cmd);
  } catch {
    return false;
  }
}

function num(args: Args | undefined, key: string): number {
  return Number(args?.[key] ?? 0);
}

export async function mockInvoke<T>(cmd: string, args?: Args): Promise<T> {
  await new Promise((r) => setTimeout(r, 60));
  if (disabled(cmd)) throw new UnavailableError(cmd);
  const result = ((): unknown => {
    switch (cmd) {
      case 'get_basic_usage':
        return mockBasicUsage(num(args, 'start'), num(args, 'end'));
      case 'get_status':
        return state.status;
      case 'get_config':
        return state.config;
      case 'set_tracking': {
        const enabled = Boolean(args?.enabled);
        state.status = { ...state.status, recorder: { ...state.status.recorder, paused: !enabled } };
        state.config = { ...state.config, tracking: { ...state.config.tracking, enabled } };
        return null;
      }
      case 'set_autostart': {
        const enabled = Boolean(args?.enabled);
        state.status = { ...state.status, autostart: enabled };
        state.config = { ...state.config, autostart: enabled };
        return null;
      }
      case 'update_break_settings': {
        const s = args?.settings as BreakSettings;
        if (s.micro.interval_secs < 60) throw 'micro.interval_secs must be between 60 and 86400';
        state.config = { ...state.config, breaks: { ...s, dnd: state.config.breaks!.dnd, fullscreen: state.config.breaks!.fullscreen } };
        return state.config;
      }
      case 'set_gamification_enabled':
        state.config = { ...state.config, gamification: { streak_min_active_minutes: 60, ...state.config.gamification, enabled: Boolean(args?.enabled) } };
        return state.config;
      case 'update_privacy_settings': {
        const s = args?.settings as PrivacySettings;
        const clean = (l: string[]) => l.map((a) => a.trim()).filter((a, i, all) => a !== '' && all.findIndex((b) => b.toLowerCase() === a.toLowerCase()) === i);
        state.config = { ...state.config, privacy: { ...s, ignored_apps: clean(s.ignored_apps), masked_title_apps: clean(s.masked_title_apps) } };
        return state.config;
      }
      case 'set_afk_threshold': {
        const secs = num(args, 'secs');
        if (secs < 30 || secs > 3600) throw 'afk_threshold_secs must be between 30 and 3600';
        state.config = { ...state.config, tracking: { ...state.config.tracking, afk_threshold_secs: secs } };
        return state.config;
      }
      case 'set_language':
        state.config = { ...state.config, language: String(args?.language) as 'system' | 'en' | 'ru' };
        return state.config;
      case 'set_onboarding_completed':
        state.config = { ...state.config, onboarding_completed: Boolean(args?.completed) };
        return state.config;
      case 'assign_category': {
        const kind = args?.kind === 'domain' ? 'domain' : 'app';
        const id = num(args, 'categoryId');
        if (!MOCK_CATEGORIES.some((c) => c.id === id)) throw new Error(`category ${id} does not exist`);
        const key = mockKey(kind, String(args?.key ?? ''));
        if (!key) throw new Error('empty pattern');
        MOCK_ASSIGNED[kind].set(key, id);
        return { rule: { id: 1000 + MOCK_ASSIGNED[kind].size, category_id: id, rule_type: kind, pattern: key, priority: 100, is_active: true, is_starter: false }, reclassified: 12 };
      }
      case 'set_activitywatch_port': {
        const port = num(args, 'port');
        if (port < 1024) throw new Error(`port ${port} is reserved; use 1024-65535`);
        if (port === 5600 && awBusy()) throw new Error('port 5600 is used by another program');
        state.status = { ...state.status, activitywatch: { enabled: true, port, listening: true, error: null, port_busy: false, extension_port: 5600 } };
        state.config = { ...state.config, activitywatch: { enabled: true, port } };
        return state.status.activitywatch;
      }
      case 'set_break_fullscreen': {
        const kind = String(args?.kind) as 'micro' | 'short' | 'long';
        const breaks = state.config.breaks!;
        state.config = { ...state.config, breaks: { ...breaks, fullscreen: { ...breaks.fullscreen, [kind]: Boolean(args?.enabled) } } };
        return state.config;
      }
      case 'set_progress_toasts':
        state.config = { ...state.config, gamification: { streak_min_active_minutes: 60, enabled: true, ...state.config.gamification, toasts: Boolean(args?.enabled) } };
        return state.config;
      case 'preview_progress_toast': {
        const detail = { seq: Date.now(), kind: 'achievement', id: 'first_break', title: 'First pause', description: 'Complete your first break', xp: 15, level: null, language: 'en' };
        window.setTimeout(() => window.dispatchEvent(new CustomEvent('lac:progress-toast', { detail })), Number(args?.delaySecs ?? 0) * 1000);
        return null;
      }
      case 'list_categories':
        return MOCK_CATEGORIES;
      case 'list_category_rules':
        return args?.categoryId == null ? MOCK_RULES : MOCK_RULES.filter((r) => r.category_id === args.categoryId);
      case 'list_uncategorized':
        return mockUncategorized(num(args, 'start'), num(args, 'end'));
      case 'get_timeline':
        return mockTimeline(num(args, 'start'), num(args, 'end'));
      case 'get_calendar_items':
        return mockCalendarItems(num(args, 'start'), num(args, 'end'));
      case 'list_planned_blocks':
      case 'list_ics_sources':
        return [];
      case 'get_day_review':
        return mockDayReview(String(args?.date));
      case 'get_day_note':
        return null;
      case 'get_widget_state':
        return mockWidgetState();
      case 'get_focus_metrics':
        return mockFocusMetrics(num(args, 'start'), num(args, 'end'));
      case 'get_metrics_series':
        return mockMetricsSeries(String(args?.startDate), String(args?.endDate), String(args?.group ?? 'day'));
      case 'get_usage_series':
        return mockUsageSeries(String(args?.startDate), String(args?.endDate), String(args?.group ?? 'day'));
      case 'get_break_state':
      case 'postpone_break':
      case 'skip_break':
      case 'finish_break':
      case 'start_break_now':
        return { ...mockBreakState(state.dnd), fullscreen: state.config.breaks!.fullscreen };
      case 'set_dnd':
        state.dnd = { enabled: Boolean(args?.enabled), until: (args?.until as number | null) ?? null };
        return { ...mockBreakState(state.dnd), fullscreen: state.config.breaks!.fullscreen };
      case 'get_break_history':
        return mockBreakHistory(num(args, 'start'), num(args, 'end'));
      case 'get_break_stats':
        return mockBreakStats(num(args, 'start'), num(args, 'end'));
      case 'get_profile':
        return MOCK_PROFILE;
      case 'get_achievements':
        return MOCK_ACHIEVEMENTS;
      case 'get_xp_history':
        return [];
      default:
        throw new UnavailableError(cmd);
    }
  })();
  return result as T;
}
