import type { ReactNode } from 'react';

type Tone = 'neutral' | 'accent' | 'success' | 'warning' | 'danger';

export function Badge({ tone = 'neutral', children }: { tone?: Tone; children: ReactNode }) {
  return <span className={`badge badge-${tone}`}>{children}</span>;
}

/** A small colour square with a text label, for categories. */
export function Swatch({ color, label }: { color: string; label: ReactNode }) {
  return (
    <span className="swatch-label">
      <span className="swatch" style={{ background: color }} aria-hidden="true" />
      {label}
    </span>
  );
}
