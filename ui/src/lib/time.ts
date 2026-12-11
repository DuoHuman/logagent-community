// Local-time period helpers. Day and week bounds use calendar arithmetic
// (setDate) rather than adding 86 400 000 ms, so DST changes do not shift
// them.

export interface Range {
  start: number;
  end: number;
}

export function startOfDay(d: Date): Date {
  const x = new Date(d);
  x.setHours(0, 0, 0, 0);
  return x;
}

export function addDays(d: Date, n: number): Date {
  const x = new Date(d);
  x.setDate(x.getDate() + n);
  return x;
}

/** Monday 00:00 of the week that contains `d`. */
export function startOfWeek(d: Date): Date {
  const x = startOfDay(d);
  const dow = (x.getDay() + 6) % 7; // Monday = 0
  return addDays(x, -dow);
}

export function dayRange(d: Date): Range {
  const s = startOfDay(d);
  return { start: s.getTime(), end: addDays(s, 1).getTime() };
}

export function weekRange(d: Date): Range {
  const s = startOfWeek(d);
  return { start: s.getTime(), end: addDays(s, 7).getTime() };
}

/** The 24 local hours of the day that contains `d`. */
export function hourRanges(d: Date): Range[] {
  const s = startOfDay(d);
  const out: Range[] = [];
  for (let h = 0; h < 24; h++) {
    const a = new Date(s);
    a.setHours(h);
    const b = new Date(s);
    b.setHours(h + 1);
    out.push({ start: a.getTime(), end: b.getTime() });
  }
  return out;
}

/** The 7 days of the week that contains `d`. */
export function weekDays(d: Date): Range[] {
  const s = startOfWeek(d);
  return Array.from({ length: 7 }, (_, i) => dayRange(addDays(s, i)));
}

export function isoDate(d: Date): string {
  const p = (n: number) => String(n).padStart(2, '0');
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}`;
}
