import { getBasicUsage } from '../api/commands';
import { api } from '../api/contracts';
import type { BasicUsage } from '../api/types';
import { hourRows, pointRows } from '../lib/series';
import type { PeriodRow } from '../lib/series';
import { addDays, dayRange, isoDate, startOfWeek } from '../lib/time';
import type { Range } from '../lib/time';
import { useResource } from './useResource';

export function useUsage(range: Range, pollMs?: number) {
  return useResource<BasicUsage>(() => getBasicUsage(range.start, range.end), [range.start, range.end], pollMs);
}

/** 24 hourly rows of the day containing `day`, from one get_timeline call. */
export function useHourly(day: Date, pollMs?: number) {
  const r = dayRange(day);
  return useResource<PeriodRow[]>(async () => hourRows(await api.getTimeline(r.start, r.end)), [r.start], pollMs);
}

/** 7 daily rows of the week containing `day` (Monday first). */
export function useWeekly(day: Date) {
  const first = startOfWeek(day);
  return useResource<PeriodRow[]>(
    async () => pointRows(await api.getUsageSeries(isoDate(first), isoDate(addDays(first, 6)), 'day')),
    [first.getTime()],
  );
}
