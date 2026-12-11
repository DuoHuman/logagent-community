export interface Bar {
  key: string;
  /** Axis label under the bar (may be empty to thin out labels). */
  axis: string;
  /** Full label for the tooltip and assistive tech. */
  label: string;
  /** Stacked values from bottom to top. */
  parts: { value: number; color: string }[];
}

interface BarChartProps {
  bars: Bar[];
  label: string;
  height?: number;
}

/** A simple vertical (optionally stacked) bar chart in SVG. */
export function BarChart({ bars, label, height = 140 }: BarChartProps) {
  const totals = bars.map((b) => b.parts.reduce((s, p) => s + p.value, 0));
  const max = Math.max(1, ...totals);
  const w = 100 / Math.max(1, bars.length);
  const gap = Math.min(1.2, w * 0.2);
  return (
    <figure className="barchart" aria-label={label}>
      <svg viewBox={`0 0 100 ${height}`} preserveAspectRatio="none" width="100%" height={height} role="img" aria-label={label}>
        <line x1="0" x2="100" y1={height - 0.5} y2={height - 0.5} className="barchart-axis" vectorEffect="non-scaling-stroke" />
        {bars.map((b, i) => {
          let y = height;
          return (
            <g key={b.key}>
              <title>{b.label}</title>
              {b.parts.map((p, j) => {
                const h = (p.value / max) * (height - 4);
                y -= h;
                return h > 0 ? <rect key={j} x={i * w + gap / 2} y={y} width={w - gap} height={h} style={{ fill: p.color }} /> : null;
              })}
            </g>
          );
        })}
      </svg>
      <div className="barchart-axis-labels" aria-hidden="true">
        {bars.map((b) => (
          <span key={b.key} style={{ width: `${w}%` }}>{b.axis}</span>
        ))}
      </div>
    </figure>
  );
}
