// The metric tiles show the backend numbers rounded, "—" for nothing to
// divide by, and the work/break ratio as "N : 1".

import { render, screen } from '@testing-library/react';
import { I18nProvider } from '../i18n';
import { MetricTiles } from '../screens/Metrics';
import type { FocusMetrics } from '../api/contracts';

const MIN = 60000;
const base: FocusMetrics = {
  start: 0, end: 1, active_ms: 120 * MIN, productive_ms: 60 * MIN, neutral_ms: 20 * MIN, distractive_ms: 20 * MIN,
  uncategorized_ms: 20 * MIN, productivity_score: 70, uncategorized_pct: 16.7, distraction_pct: 16.7,
  focus_ms: 60 * MIN, focus_pct: 50, focus_blocks: 2, longest_focus_ms: 40 * MIN, focus_min_minutes: 25,
  work_ms: 120 * MIN, break_ms: 10 * MIN, break_count: 2, ratio: 12, minutes_per_break: 60,
};

describe('metric tiles', () => {
  it('formats the four metrics', () => {
    render(<I18nProvider><MetricTiles m={base} /></I18nProvider>);
    expect(screen.getByText('70')).toBeInTheDocument();
    expect(screen.getByText('50%')).toBeInTheDocument();
    expect(screen.getByText('17%')).toBeInTheDocument();
    expect(screen.getByText('12.0 : 1')).toBeInTheDocument();
    expect(screen.getByText('17% uncategorized, not counted')).toBeInTheDocument();
    expect(screen.getByText('2 blocks of 25+ min, longest 40 min')).toBeInTheDocument();
  });

  it('shows a dash when there is nothing to divide by', () => {
    render(
      <I18nProvider>
        <MetricTiles m={{ ...base, productivity_score: null, focus_pct: null, distraction_pct: null, ratio: null, minutes_per_break: null, uncategorized_pct: null }} />
      </I18nProvider>,
    );
    expect(screen.getAllByText('—')).toHaveLength(4);
    expect(screen.getByText('No breaks taken')).toBeInTheDocument();
  });
});
