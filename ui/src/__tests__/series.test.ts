import { hourRows, sumSplit } from '../lib/series';
import type { Timeline } from '../api/contracts';
import { playSound } from '../lib/sounds';

describe('timeline adapter', () => {
  it('builds hourly rows with away time and the top category', () => {
    const h0 = new Date(2026, 11, 10, 9).getTime();
    const h1 = new Date(2026, 11, 10, 10).getTime();
    const tl: Timeline = {
      start: h0,
      end: h1 + 3600000,
      merge_gap_ms: 60000,
      sessions: [],
      away: [{ start: h0 + 50 * 60000, end: h1 + 10 * 60000, ongoing: false }],
      hours: [
        { start: h0, active_ms: 40 * 60000, by_category: [{ category_id: 1, ms: 40 * 60000 }] },
        { start: h1, active_ms: 0, by_category: [] },
      ],
      legend: [{ category_id: 1, name: 'Development', color: '#10B981', label: 'productive' }],
    };
    const rows = hourRows(tl);
    expect(rows[0].afk_ms).toBe(10 * 60000);
    expect(rows[1].afk_ms).toBe(10 * 60000);
    expect(rows[0].top?.name).toBe('Development');
    expect(rows[1].top).toBeNull();
  });

  it('sums label splits', () => {
    const z = { productive_ms: 1, neutral_ms: 2, distractive_ms: 3, uncategorized_ms: 4 };
    expect(sumSplit([z, z])).toEqual({ productive_ms: 2, neutral_ms: 4, distractive_ms: 6, uncategorized_ms: 8 });
  });
});

describe('sounds', () => {
  it('plays only known keys from sounds/<key>.mp3', () => {
    const played: string[] = [];
    const Orig = window.Audio;
    (window as unknown as { Audio: unknown }).Audio = class {
      constructor(public src: string) {
        played.push(src);
      }
      play() {
        return Promise.resolve();
      }
    };
    playSound('level-up');
    playSound('../../etc');
    playSound(null);
    window.Audio = Orig;
    expect(played).toEqual(['sounds/level-up.mp3']);
  });
});
