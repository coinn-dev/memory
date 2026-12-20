import { ABOUT_ID, notesToText, webSearch, type Exec } from './gemini';
import { run, type Undo } from './actions';
import { entries, eventsText, googleSource, isGoogle, refresh, sourceName } from './cal';
import { all, get } from './store';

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
    if (name === 'search_notes') return searchNotes(String(args.query ?? ''));
    if (name === 'calendar') return calendarRange(args);
    if (name === 'google_calendar') {
      const src = googleSource();
      if (!src) return { error: "Google Calendar isn't connected. Tell them to tap Calendar settings → Add a calendar → Google." };
      const { changeGoogle } = await import('./gcal');
      try {
        const r = await changeGoogle(args);
        if ('ok' in r) {
          done.push(`${args.action === 'add' ? 'Added to' : args.action === 'delete' ? 'Removed from' : 'Changed in'} Google Calendar${r.title || args.title ? ': ' + (r.title || args.title) : ''}`);
          refresh(src.id);
          after?.();
        }
        return r;
      } catch (e: any) {
        return { error: e?.message ?? String(e) };
      }
    }
    const r = run(name, args, undo, done);
    after?.();
    return r;
  };
}

/** Notes matching any of the words (title, text, items), full text, best matches first. */
export function searchNotes(q: string): object {
  const words = q.toLowerCase().split(/\W+/).filter((w) => w.length > 1);
  if (!words.length) return { error: 'query is empty' };
  const scored = all()
    .filter((n) => n.id !== ABOUT_ID)
    .map((n) => {
      const hay = [n.title, n.body, ...n.items.map((i) => i.text)].join('\n').toLowerCase();
      return { n, score: words.reduce((a, w) => a + (hay.includes(w) ? 1 + +n.title.toLowerCase().includes(w) : 0), 0) };
    })
    .filter((x) => x.score > 0)
    .sort((a, b) => b.score - a.score || b.n.updated - a.n.updated)
    .slice(0, 12)
    .map((x) => x.n);
  return scored.length ? { found: scored.length, notes: notesToText(scored) } : { found: 0, notes: '' };
}

/** Events and timed notes over any range. */
export function calendarRange(a: any): object {
  const d = (s: unknown) => {
    const m = /^(\d{4})-(\d\d)-(\d\d)$/.exec(String(s ?? ''));
    return m ? +new Date(+m[1], +m[2] - 1, +m[3]) : NaN;
  };
  const from = d(a.from), to = d(a.to);
  if (isNaN(from) || isNaN(to)) return { error: 'from and to must be YYYY-MM-DD' };
  const list = entries(from, to + 864e5).slice(0, 200);
  const t = (x: number) => new Date(x).toLocaleTimeString('en-GB', { hour: '2-digit', minute: '2-digit' });
  return {
    events: list.map((e) => `${new Date(e.start).toLocaleDateString('en-CA')} ${e.allDay ? 'all day' : t(e.start) + (e.end > e.start ? '–' + t(e.end) : '')} ${e.title} (${sourceName(e.src)})${isGoogle(e.src) && e.uid ? ` [gcal:${e.uid}]` : ''}`),
  };
}
