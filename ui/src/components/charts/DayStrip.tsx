export interface StripCell {
  /** Label for assistive tech and the tooltip, e.g. "10:00 Development, 45 min". */
  label: string;
  /** Category colour of the cell, null when nothing was recorded. */
  color: string | null;
  /** Share of the cell that was active, 0..1. */
  fill: number;
}

interface DayStripProps {
  cells: StripCell[];
  /** Tick labels under the strip, placed at cell indexes. */
  ticks: { index: number; label: string }[];
  label: string;
}

/** A one-row strip of the day, one cell per hour, coloured by the top category. */
export function DayStrip({ cells, ticks, label }: DayStripProps) {
  return (
    <figure className="daystrip" aria-label={label}>
      <div className="daystrip-row" role="list">
        {cells.map((c, i) => (
          <div key={i} role="listitem" className="daystrip-cell" title={c.label} aria-label={c.label}>
            {c.color && c.fill > 0 && (
              <div className="daystrip-fill" style={{ background: c.color, height: `${Math.max(12, c.fill * 100)}%` }} />
            )}
          </div>
        ))}
      </div>
      <div className="daystrip-ticks" aria-hidden="true">
        {ticks.map((tk) => (
          <span key={tk.index} style={{ left: `${(tk.index / cells.length) * 100}%` }}>{tk.label}</span>
        ))}
      </div>
    </figure>
  );
}
