import type { Repeat, Slot } from './store';

const DAY = 864e5;

export function step(t: number, r: Repeat): number {
  const d = new Date(t);
  if (r === 'day') d.setDate(d.getDate() + 1);
  else if (r === 'week') d.setDate(d.getDate() + 7);
  else if (r === 'month') d.setMonth(d.getMonth() + 1);
  else return Infinity;
  return +d;
}

/** First occurrence strictly after `after`. */
export function nextAfter(t: number, r: Repeat, after: number): number {
  let x = step(t, r);
  while (x <= after) x = step(x, r);
  return x;
}

/** Upcoming occurrences starting at the first one in the future. */
export function occurrences(t: number, r: Repeat | undefined, n: number): number[] {
  const now = Date.now();
  if (!r) return t > now ? [t] : [];
  let x = t > now ? t : nextAfter(t, r, now);
  const out: number[] = [];
  while (out.length < n) out.push(x), (x = step(x, r));
  return out;
}

const startOfDay = (t: number) => new Date(t).setHours(0, 0, 0, 0);
const hmOf = (d: Date) => d.toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' });

export function fmtDue(t: number, slot?: Slot): string {
  const d = new Date(t);
  const hm = (d: Date) => slot ?? hmOf(d);
  const days = Math.round((startOfDay(t) - startOfDay(Date.now())) / DAY);
  if (days === 0) return `Today ${hm(d)}`;
  if (days === 1) return `Tomorrow ${hm(d)}`;
  if (days === -1) return `Yesterday ${hm(d)}`;
  if (days > 1 && days < 7) return `${d.toLocaleDateString([], { weekday: 'short' })} ${hm(d)}`;
  return d.toLocaleDateString([], { month: 'short', day: 'numeric' }) + ` ${hm(d)}`;
}

export function ago(t: number): string {
  const s = (Date.now() - t) / 1000;
  if (s < 60) return 'just now';
  if (s < 3600) return `${Math.floor(s / 60)}m ago`;
  if (s < 86400) return `${Math.floor(s / 3600)}h ago`;
  return `${Math.floor(s / 86400)}d ago`;
}

const at = (days: number, h: number) => {
  const d = new Date();
  d.setDate(d.getDate() + days);
  d.setHours(h, 0, 0, 0);
  return +d;
};

export function presets(): [string, number][] {
  const now = Date.now();
  const evening = at(0, 18) > now + 30 * 60e3 ? at(0, 18) : at(1, 18);
  const mon = new Date();
  mon.setDate(mon.getDate() + (((8 - mon.getDay()) % 7) || 7));
  mon.setHours(9, 0, 0, 0);
  return [
    ['In 1 hour', Math.ceil((now + 3600e3) / 300e3) * 300e3],
    [at(0, 18) === evening ? 'This evening' : 'Tomorrow evening', evening],
    ['Tomorrow 9:00', at(1, 9)],
    ['Next Monday', +mon],
  ];
}

/** Value for <input type="datetime-local">. */
export function toLocalInput(t?: number) {
  if (!t) return '';
  const d = new Date(t - new Date(t).getTimezoneOffset() * 60e3);
  return d.toISOString().slice(0, 16);
}
