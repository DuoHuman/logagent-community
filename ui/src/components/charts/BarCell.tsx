interface BarCellProps {
  value: number;
  max: number;
  color?: string;
  label: string;
}

/** A thin horizontal bar with its value, for a table cell. */
export function BarCell({ value, max, color, label }: BarCellProps) {
  const pct = max > 0 ? Math.max(0, Math.min(100, (value / max) * 100)) : 0;
  return (
    <div className="barcell">
      <div className="barcell-track" aria-hidden="true">
        <div className="barcell-fill" style={{ width: `${pct}%`, background: color ?? 'var(--accent)' }} />
      </div>
      <span className="barcell-value">{label}</span>
    </div>
  );
}
