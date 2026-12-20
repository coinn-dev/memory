import { googleFetch, googleToken } from './drive';
import type { CalEvent, CalSource } from './cal';

/*
 * Google Calendar, straight from the person's Google account (their main calendar): shown in
 * Memory's calendar, and the assistant can add, move and delete events on it.
 * Asked for on its own (scope calendar.events), so Drive sync keeps working without it.
 */

export const CAL_SCOPE = ['https://www.googleapis.com/auth/calendar.events'];
const API = 'https://www.googleapis.com/calendar/v3/calendars/primary/events';

/** Shows Google's sheet asking for calendar access. */
export const connect = () => googleToken(CAL_SCOPE, true);

const day = (s: string) => {
  const [y, m, d] = s.split('-').map(Number);
  return +new Date(y, m - 1, d);
};

export async function fetchGoogle(s: CalSource, from: number, to: number): Promise<CalEvent[]> {
  const out: CalEvent[] = [];
  let page = '';
  for (let n = 0; n < 12; n++) {
    const q = new URLSearchParams({ singleEvents: 'true', orderBy: 'startTime', maxResults: '2500', timeMin: new Date(from).toISOString(), timeMax: new Date(to).toISOString() });
    if (page) q.set('pageToken', page);
    const r = await googleFetch(CAL_SCOPE, `${API}?${q}`);
    if (r.status === 403) throw new Error('Google Calendar access was turned off. Connect it again (Calendar settings → Google).');
    if (!r.ok) throw new Error(`Google Calendar ${r.status}`);
    const j = await r.json();
    for (const e of j.items ?? []) {
      if (e.status === 'cancelled') continue;
      const allDay = !!e.start?.date;
      const start = allDay ? day(e.start.date) : Date.parse(e.start?.dateTime);
      const end = allDay ? day(e.end?.date ?? e.start.date) : Date.parse(e.end?.dateTime ?? e.start?.dateTime);
      if (isNaN(start)) continue;
      out.push({ src: s.id, uid: e.id, title: e.summary || '(No title)', start, end: Math.max(end, start), allDay, where: e.location, link: e.htmlLink });
    }
    page = j.nextPageToken;
    if (!page) break;
  }
  return out;
}

/** "2026-12-21T15:00" or "2026-12-21" → Google's start/end shape. */
function when(s: string, allDay: boolean) {
  if (allDay) return { date: s.slice(0, 10) };
  const t = new Date(s.length === 10 ? s + 'T09:00' : s);
  if (isNaN(+t)) throw new Error(`bad time ${s}`);
  return { dateTime: t.toISOString(), timeZone: Intl.DateTimeFormat().resolvedOptions().timeZone };
}

const nextDay = (s: string) => {
  const t = new Date(day(s.slice(0, 10)));
  t.setDate(t.getDate() + 1);
  return t.toLocaleDateString('en-CA');
};

export interface GcalArgs {
  action: 'add' | 'update' | 'delete';
  id?: string;
  title?: string;
  start?: string;
  end?: string;
  all_day?: boolean;
  where?: string;
  details?: string;
}

/** Changes the person's Google Calendar. Returns what happened, for the assistant. */
export async function changeGoogle(a: GcalArgs): Promise<{ ok: true; id?: string; title?: string } | { error: string }> {
  const json = { 'content-type': 'application/json' };
  if (a.action === 'delete') {
    if (!a.id) return { error: 'id is required' };
    const r = await googleFetch(CAL_SCOPE, `${API}/${encodeURIComponent(a.id)}`, { method: 'DELETE' });
    return r.ok || r.status === 410 ? { ok: true } : { error: `Google Calendar ${r.status}` };
  }
  const body: any = {};
  if (a.title != null) body.summary = a.title;
  if (a.where != null) body.location = a.where;
  if (a.details != null) body.description = a.details;
  if (a.start) {
    const allDay = a.all_day ?? a.start.length === 10;
    body.start = when(a.start, allDay);
    body.end = when(a.end || (allDay ? nextDay(a.start) : new Date(+new Date(a.start) + 60 * 60e3).toISOString()), allDay);
    if (allDay && a.end && a.end.slice(0, 10) === a.start.slice(0, 10)) body.end = { date: nextDay(a.start) };
  } else if (a.end) body.end = when(a.end, !!a.all_day);
  if (a.action === 'add') {
    if (!body.summary || !body.start) return { error: 'title and start are required' };
    const r = await googleFetch(CAL_SCOPE, API, { method: 'POST', headers: json, body: JSON.stringify(body) });
    if (!r.ok) return { error: `Google Calendar ${r.status}` };
    const j = await r.json();
    return { ok: true, id: j.id, title: j.summary };
  }
  if (!a.id) return { error: 'id is required' };
  const r = await googleFetch(CAL_SCOPE, `${API}/${encodeURIComponent(a.id)}`, { method: 'PATCH', headers: json, body: JSON.stringify(body) });
  if (!r.ok) return { error: r.status === 404 ? 'No event with that id' : `Google Calendar ${r.status}` };
  const j = await r.json();
  return { ok: true, id: j.id, title: j.summary };
}
