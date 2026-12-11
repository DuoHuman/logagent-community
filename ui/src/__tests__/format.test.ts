import { formatDuration, percent } from '../lib/format';
import { translate } from '../i18n';
import type { TFunction } from '../i18n';
import { addDays, dayRange, hourRanges, startOfWeek, weekRange } from '../lib/time';

const en: TFunction = (k, v) => translate('en', k, v);
const ru: TFunction = (k, v) => translate('ru', k, v);

describe('formatDuration', () => {
  it.each([
    [0, '0 min'],
    [29_000, '0 min'],
    [31_000, '1 min'],
    [45 * 60000, '45 min'],
    [60 * 60000, '1 h'],
    [125 * 60000, '2 h 05 min'],
    [-5000, '0 min'],
  ])('%i ms -> %s', (ms, out) => {
    expect(formatDuration(ms, en)).toBe(out);
  });

  it('uses the language units', () => {
    expect(formatDuration(125 * 60000, ru)).toBe('2 ч 05 мин');
  });
});

describe('percent', () => {
  it('rounds and guards a zero total', () => {
    expect(percent(1, 3)).toBe(33);
    expect(percent(5, 0)).toBe(0);
  });
});

describe('periods', () => {
  it('a day is midnight to midnight', () => {
    const r = dayRange(new Date(2026, 2, 15, 13, 30));
    expect(new Date(r.start).getHours()).toBe(0);
    expect(new Date(r.end).getDate()).toBe(16);
  });
  it('a week starts on Monday and spans 7 calendar days', () => {
    const wed = new Date(2026, 11, 9, 10);
    expect(startOfWeek(wed).getDay()).toBe(1);
    const r = weekRange(wed);
    expect(new Date(r.end).getTime()).toBe(addDays(startOfWeek(wed), 7).getTime());
  });
  it('has 24 contiguous hours', () => {
    const hs = hourRanges(new Date(2026, 5, 1));
    expect(hs).toHaveLength(24);
    for (let i = 1; i < 24; i++) expect(hs[i].start).toBe(hs[i - 1].end);
  });
});
