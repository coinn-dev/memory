import { ABOUT_ID, webSearch, type Exec } from './gemini';
import { run, type Undo } from './actions';
import { entries, eventsText } from './cal';
import { get } from './store';

/** "About me" as plain lines for the prompt. */
export function aboutText(): string {
  const n = get(ABOUT_ID);
  if (!n || n.deleted) return '';
  return [n.body.trim(), ...n.items.map((i) => i.text.trim())].filter(Boolean).map((t) => `- ${t}`).join('\n');
}

/** Calendar context for the assistant: two weeks back for "did I…", eight weeks ahead for planning. */
export const assistantEvents = () => eventsText(56);

const hhmm = (s: unknown, d: number) => {
  const m = /^(\d\d?):(\d\d)$/.exec(String(s ?? ''));
  return m ? +m[1] * 60 + +m[2] : d;
};
const fmt = (min: number) => `${String(Math.floor(min / 60)).padStart(2, '0')}:${String(min % 60).padStart(2, '0')}`;

/** Free gaps on one day from events and timed notes. */
export function freeTime(a: any): object {
  const m = /^(\d{4})-(\d\d)-(\d\d)$/.exec(String(a.date ?? ''));
  if (!m) return { error: 'date must be YYYY-MM-DD' };
  const day = +new Date(+m[1], +m[2] - 1, +m[3]);
  const from = hhmm(a.from, 7 * 60);
  const to = hhmm(a.to, 22 * 60);
  const min = Math.max(5, Number(a.min_minutes) || 30);
  const busy: [number, number, string][] = [];
  const allDay: string[] = [];
  for (const e of entries(day, day + 864e5)) {
    if (e.allDay) {
      allDay.push(e.title);
      continue;
    }
    const s = Math.round((e.start - day) / 6e4);
    // notes are points in time: give them a nominal 30 minutes (a slot: 2 hours)
    const end = e.end > e.start ? Math.round((e.end - day) / 6e4) : s + (e.slot ? 120 : 30);
    busy.push([Math.max(s, 0), Math.min(end, 24 * 60), e.title]);
  }
  busy.sort((x, y) => x[0] - y[0]);
  const free: string[] = [];
  let t = from;
  for (const [s, e] of busy) {
    if (s - t >= min && s > t) free.push(`${fmt(t)}–${fmt(Math.min(s, to))}`);
    t = Math.max(t, e);
    if (t >= to) break;
  }
  if (to - t >= min) free.push(`${fmt(t)}–${fmt(to)}`);
  return { free, busy: busy.map(([s, e, n]) => `${fmt(s)}–${fmt(e)} ${n}`), all_day: allDay };
}

/** The assistant's tools: note changes (with undo), plus lookups. */
export function assistantExec(key: string, model: string, signal: AbortSignal, undo: Undo, done: string[], after?: () => void): Exec {
  return async (name, args) => {
    if (name === 'web_search') {
      done.push(`Searched: ${String(args.query ?? '')}`);
      after?.();
      return webSearch(key, model, String(args.query ?? ''), signal);
    }
    if (name === 'free_time') return freeTime(args);
    const r = run(name, args, undo, done);
    after?.();
    return r;
  };
}
